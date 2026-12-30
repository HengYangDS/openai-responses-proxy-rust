//! Loopback HTTP server and route dispatch.

use std::io::BufReader;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::control;
use super::transport::{ConnectionIo, HandlerTransport, LineRead};

pub const IDLE_KEEPALIVE_TIMEOUT_SECONDS: f64 = 5.0;
pub const MAX_REQUEST_LINE_BYTES: usize = 8192;
pub const MAX_HEADER_LINE_BYTES: usize = 8192;
pub const MAX_HEADER_COUNT: usize = 100;

#[derive(Clone, Debug)]
pub struct Bindings {
    pub control: control::Bindings,
    pub server_version: String,
}

#[derive(Debug)]
pub struct ResilientProxyServer {
    pub bindings: Bindings,
    listener: TcpListener,
    stop: AtomicBool,
}

impl ResilientProxyServer {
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
        let _ = listener.set_nonblocking(true);
        Ok(Self {
            bindings,
            listener,
            stop: AtomicBool::new(false),
        })
    }

    pub fn service_actions(&self) {}

    pub fn server_close(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn serve_forever(self: &Arc<Self>) {
        while !self.stop.load(Ordering::SeqCst) {
            match self.listener.accept() {
                Ok((stream, address)) => {
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs_f64(
                        IDLE_KEEPALIVE_TIMEOUT_SECONDS,
                    )));
                    let server = Arc::clone(self);
                    let _ = std::thread::Builder::new()
                        .name("responses-proxy-connection".to_string())
                        .spawn(move || {
                            if let Ok(mut handler) = Handler::new(server, stream, address) {
                                handler.handle_connection();
                            }
                        });
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    self.service_actions();
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => {
                    if self.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct Handler {
    pub server: Arc<ResilientProxyServer>,
    io: Arc<Mutex<ConnectionIo>>,
    client_host: String,
    client_port: u16,
    pub headers: Map<String, Value>,
    pub path: String,
    pub command: String,
    raw_requestline: Vec<u8>,
}

impl Handler {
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
        let _handler = openai_responses_proxy_rust_relay::relay::begin_handler();
        self.dispatch();
        !self.lock_io().close_connection
    }

    fn handle_connection(&mut self) {
        while self.handle_one_request() {}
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
        let result = openai_responses_proxy_rust_relay::relay::relay(
            &mut handler_value,
            &transport,
            method.to_string(),
        );
        let response_started = self.lock_io().response_started;
        if let Err(error) = result
            && !response_started
        {
            self.send_error(500, &format!("relay unavailable: {error}"));
        }
    }

    pub fn send_response(&mut self, status: i64) {
        self.lock_io().send_response(status, false);
    }

    pub fn send_header(&mut self, name: &str, value: &str) {
        self.lock_io().send_header(name, value);
    }

    pub fn end_headers(&mut self) {
        let _ = self.lock_io().end_headers();
    }

    pub fn write_body(&mut self, data: &[u8]) -> errors::Result<()> {
        self.lock_io().write(data)
    }

    pub fn send_error(&mut self, status: i64, message: &str) {
        self.lock_io().send_error(status, message);
    }
}
