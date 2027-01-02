//! Loopback HTTP server and route dispatch.

use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::control;
use super::transport::{ConnectionIo, HandlerTransport, LineRead};

/// Idle keep-alive timeout in seconds.
pub const IDLE_KEEPALIVE_TIMEOUT_SECONDS: f64 = 5.0;
/// Maximum HTTP request line length in bytes.
pub const MAX_REQUEST_LINE_BYTES: usize = 8192;
/// Maximum HTTP header line length in bytes.
pub const MAX_HEADER_LINE_BYTES: usize = 8192;
/// Maximum number of HTTP headers per request.
pub const MAX_HEADER_COUNT: usize = 100;
/// Maximum concurrent client connections.
pub const MAX_CONNECTIONS: usize = 128;
/// Maximum seconds the close path waits for active connections to drain.
pub const DRAIN_TIMEOUT_SECONDS: f64 = 10.0;

/// Server bindings: lifecycle projections, version banner and relay context.
#[derive(Clone, Debug)]
pub struct Bindings {
    /// Lifecycle route bindings.
    pub control: control::Bindings,
    /// The `Server` header value.
    pub server_version: String,
    /// The relay context shared by request handlers.
    pub context: Arc<openai_responses_proxy_rust_relay::relay::RelayContext>,
}

/// The loopback HTTP server with bounded connections and graceful close.
#[derive(Debug)]
pub struct ResilientProxyServer {
    /// The server bindings shared with handlers.
    pub bindings: Bindings,
    listener: TcpListener,
    stop: AtomicBool,
    active: Mutex<usize>,
    drained: Condvar,
}

#[derive(Debug)]
pub(super) struct ConnectionSlot {
    server: Arc<ResilientProxyServer>,
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        let mut active = self
            .server
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *active = active.saturating_sub(1);
        if *active == 0 {
            self.server.drained.notify_all();
        }
    }
}

impl ResilientProxyServer {
    /// Bind the listener at `address`; `bind_and_activate` is accepted for compatibility and ignored.
    pub fn new(
        address: (String, i64),
        bindings: Bindings,
        bind_and_activate: bool,
    ) -> errors::Result<Self> {
        let _ = bind_and_activate;
        let port = u16::try_from(address.1)
            .map_err(|_| errors::labelled(errors::OUT_OF_RANGE, "port must be 0-65535"))?;
        let listener =
            TcpListener::bind((address.0.as_str(), port)).map_err(|error| error.to_string())?;
        Self::build(listener, bindings)
    }

    fn build(listener: TcpListener, bindings: Bindings) -> errors::Result<Self> {
        listener.local_addr().map_err(|error| error.to_string())?;
        Ok(Self {
            bindings,
            listener,
            stop: AtomicBool::new(false),
            active: Mutex::new(0),
            drained: Condvar::new(),
        })
    }

    /// Placeholder service-action hook; currently a no-op.
    pub fn service_actions(&self) {}

    /// The bound local socket address.
    pub fn local_addr(&self) -> errors::Result<SocketAddr> {
        self.listener
            .local_addr()
            .map_err(|error| errors::plain(error.to_string()))
    }

    pub(super) fn acquire_slot(self: &Arc<Self>) -> Option<ConnectionSlot> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *active >= MAX_CONNECTIONS {
            return None;
        }
        *active += 1;
        Some(ConnectionSlot {
            server: Arc::clone(self),
        })
    }

    #[cfg(test)]
    pub(super) fn active_connections(&self) -> usize {
        *self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Signal the accept loop to stop and wake it with a connection to the bound address (loopback for unspecified binds).
    pub fn server_close(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // The wake-up connect assumes a loopback or unspecified bind address.
        if let Ok(address) = self.listener.local_addr() {
            let target = match address.ip() {
                IpAddr::V4(ip) if ip.is_unspecified() => {
                    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), address.port())
                }
                IpAddr::V6(ip) if ip.is_unspecified() => {
                    SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), address.port())
                }
                _ => address,
            };
            let _ = TcpStream::connect_timeout(&target, Duration::from_secs(1));
        }
    }

    /// Accept connections until the server is closed, serving each through a handler thread.
    pub fn serve_forever(self: &Arc<Self>) {
        while !self.stop.load(Ordering::SeqCst) {
            match self.listener.accept() {
                Ok((stream, address)) => {
                    if self.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    self.start_connection(stream, address);
                }
                Err(_) => {
                    if self.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    self.service_actions();
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        self.drain();
    }

    fn start_connection(self: &Arc<Self>, stream: TcpStream, address: SocketAddr) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs_f64(
            IDLE_KEEPALIVE_TIMEOUT_SECONDS,
        )));
        let Some(slot) = self.acquire_slot() else {
            reject_connection(stream);
            return;
        };
        let server = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("responses-proxy-connection".to_string())
            .spawn(move || {
                let _slot = slot;
                if let Ok(mut handler) = Handler::new(server, stream, address) {
                    handler.handle_connection();
                }
            });
    }

    fn drain(&self) {
        let deadline = Instant::now() + Duration::from_secs_f64(DRAIN_TIMEOUT_SECONDS);
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while *active > 0 {
            let Some(remaining) = deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
            else {
                break;
            };
            let (guard, timeout) = self
                .drained
                .wait_timeout(active, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            active = guard;
            if timeout.timed_out() {
                break;
            }
        }
    }
}

fn reject_connection(mut stream: TcpStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let _ = stream.write_all(
        b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let mut sink = [0u8; 512];
    while let Ok(read) = stream.read(&mut sink) {
        if read == 0 {
            break;
        }
    }
}

/// One HTTP request handler bound to the server and a connection.
#[derive(Debug)]
pub struct Handler {
    /// The owning server.
    pub server: Arc<ResilientProxyServer>,
    io: Arc<Mutex<ConnectionIo>>,
    client_host: String,
    client_port: u16,
    /// Parsed request headers by name.
    pub headers: Map<String, Value>,
    /// The request path.
    pub path: String,
    /// The request method (for example `GET` or `POST`).
    pub command: String,
    raw_requestline: Vec<u8>,
}

impl Handler {
    /// Build a handler for an accepted connection.
    pub fn new(
        server: Arc<ResilientProxyServer>,
        stream: TcpStream,
        address: SocketAddr,
    ) -> errors::Result<Self> {
        let reader_stream = stream.try_clone().map_err(|error| error.to_string())?;
        let server_version = server.bindings.server_version.clone();
        let io = Arc::new(Mutex::new(ConnectionIo::new(
            stream,
            BufReader::new(reader_stream),
            server_version,
        )));
        Ok(Self {
            server,
            io,
            client_host: address.ip().to_string(),
            client_port: address.port(),
            headers: Map::new(),
            path: String::new(),
            command: String::new(),
            raw_requestline: Vec::new(),
        })
    }

    fn lock_io(&self) -> std::sync::MutexGuard<'_, ConnectionIo> {
        self.io
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn parse_request(&mut self) -> errors::Result<bool> {
        self.headers.clear();
        self.raw_requestline.clear();
        self.lock_io().header_entries.clear();
        let idle_deadline =
            Instant::now() + Duration::from_secs_f64(IDLE_KEEPALIVE_TIMEOUT_SECONDS);
        let mut line = Vec::new();
        let read = self
            .lock_io()
            .read_line(&mut line, MAX_REQUEST_LINE_BYTES, idle_deadline);
        match read {
            LineRead::Line => {}
            LineRead::Eof | LineRead::Closed => return Ok(false),
            LineRead::TooLong => {
                self.send_error(414, "Request line too long");
                return Ok(false);
            }
            LineRead::Timeout if line.is_empty() => return Ok(false),
            LineRead::Timeout => {
                self.send_error(408, "Request timeout");
                return Ok(false);
            }
        }
        let deadline = Instant::now() + Duration::from_secs_f64(IDLE_KEEPALIVE_TIMEOUT_SECONDS);
        self.raw_requestline = line.clone();
        let text = String::from_utf8_lossy(&line);
        let trimmed = text.trim_end_matches(['\r', '\n']);
        let mut parts = trimmed.split_whitespace();
        let (Some(command), Some(path), Some(version)) = (parts.next(), parts.next(), parts.next())
        else {
            self.send_error(400, "Bad request syntax");
            return Ok(false);
        };
        self.command = command.to_string();
        self.path = path.to_string();
        {
            let mut io = self.lock_io();
            io.http_version = version.to_string();
        }
        let mut header_count = 0usize;
        loop {
            let mut header_line = Vec::new();
            let read = self
                .lock_io()
                .read_line(&mut header_line, MAX_HEADER_LINE_BYTES, deadline);
            match read {
                LineRead::Line => {
                    let header_text = String::from_utf8_lossy(&header_line);
                    let header = header_text.trim_end_matches(['\r', '\n']);
                    if header.is_empty() {
                        break;
                    }
                    header_count += 1;
                    if header_count > MAX_HEADER_COUNT {
                        self.send_error(431, "Too many headers");
                        return Ok(false);
                    }
                    if let Some((name, value)) = header.split_once(':') {
                        let name = name.trim().to_string();
                        let value = value.trim().to_string();
                        self.headers
                            .entry(name.clone())
                            .or_insert_with(|| Value::String(value.clone()));
                        self.lock_io().header_entries.push((name, value));
                    }
                }
                LineRead::Eof => break,
                LineRead::TooLong => {
                    self.send_error(431, "Header line too long");
                    return Ok(false);
                }
                LineRead::Timeout => {
                    self.send_error(408, "Request timeout");
                    return Ok(false);
                }
                LineRead::Closed => {
                    self.send_error(400, "Bad request syntax");
                    return Ok(false);
                }
            }
        }
        {
            let mut io = self.lock_io();
            let close = io.header_entries.iter().any(|(name, value)| {
                name.eq_ignore_ascii_case("connection")
                    && value
                        .split(',')
                        .any(|option| option.trim().eq_ignore_ascii_case("close"))
            });
            if close || io.http_version.eq_ignore_ascii_case("HTTP/1.0") {
                io.close_connection = true;
            }
            let _ = io.set_read_timeout(None);
        }
        Ok(true)
    }

    fn handle_one_request(&mut self) -> bool {
        self.command.clear();
        self.path.clear();
        {
            let mut io = self.lock_io();
            io.reset_response();
            let _ = io.set_read_timeout(Some(Duration::from_secs_f64(
                IDLE_KEEPALIVE_TIMEOUT_SECONDS,
            )));
        }
        match self.parse_request() {
            Ok(true) => {}
            Ok(false) => return false,
            Err(_) => return false,
        }
        let _handler = self.server.bindings.context.begin_handler();
        self.dispatch();
        !self.lock_io().close_connection
    }

    fn handle_connection(&mut self) {
        while !self.server.stop.load(Ordering::SeqCst) {
            if !self.handle_one_request() {
                break;
            }
        }
        self.lock_io().close_gracefully();
    }

    fn dispatch(&mut self) {
        let method = self.command.clone();
        let path = self.path.clone();
        match (method.as_str(), path.as_str()) {
            ("GET", "/healthz") => {
                let bindings = self.server.bindings.control.clone();
                let _ = control::send_status(self, &bindings);
            }
            ("POST" | "GET" | "DELETE" | "PATCH" | "PUT", _) => self.relay(&method),
            _ => {
                self.send_error(501, "Unsupported method");
            }
        }
    }

    fn relay(&mut self, method: &str) {
        let transport = HandlerTransport::new(Arc::clone(&self.io));
        let mut attrs = Map::new();
        attrs.insert(
            "client_address".to_string(),
            json!([self.client_host, self.client_port]),
        );
        attrs.insert("headers".to_string(), Value::Object(self.headers.clone()));
        attrs.insert("path".to_string(), Value::String(self.path.clone()));
        attrs.insert("command".to_string(), Value::String(method.to_string()));
        let mut handler_value = json!({"$object": "Handler", "attrs": attrs});
        let result =
            self.server
                .bindings
                .context
                .relay(&mut handler_value, &transport, method.to_string());
        let response_started = self.lock_io().response_started;
        if let Err(error) = result
            && !response_started
        {
            self.send_error(500, &format!("relay unavailable: {error}"));
        }
    }

    /// Record the response status and default headers.
    pub fn send_response(&mut self, status: i64) {
        self.lock_io().send_response(status, false);
    }

    /// Append one response header.
    pub fn send_header(&mut self, name: &str, value: &str) {
        self.lock_io().send_header(name, value);
    }

    /// Write the response head with the recorded status and headers.
    pub fn end_headers(&mut self) {
        let _ = self.lock_io().end_headers();
    }

    /// Write response body bytes.
    pub fn write_body(&mut self, data: &[u8]) -> errors::Result<()> {
        self.lock_io().write(data)
    }

    /// Send a plain-text error response and mark the connection to close.
    pub fn send_error(&mut self, status: i64, message: &str) {
        self.lock_io().send_error(status, message);
    }
}
