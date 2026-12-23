//! Loopback HTTP server and route dispatch, ported from `serving/server.py`.

use std::collections::HashMap;
use std::io::BufReader;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::control;
use super::handoff::transaction::monotonic;
use super::transport::{ConnectionIo, HandlerTransport};

pub const IDLE_KEEPALIVE_TIMEOUT_SECONDS: f64 = 5.0;

#[derive(Clone)]
pub struct Bindings {
    pub control: control::Bindings,
    pub server_version: String,
}

pub struct ResilientProxyServer {
    pub bindings: Bindings,
    listener: TcpListener,
    accepted: Mutex<HashMap<u64, f64>>,
    server_name: String,
    server_port: i64,
    stop: AtomicBool,
}

impl ResilientProxyServer {
    pub fn new(
        address: (String, i64),
        bindings: Bindings,
        bind_and_activate: bool,
    ) -> Result<Self, String> {
        let _ = bind_and_activate;
        let port = u16::try_from(address.1)
            .map_err(|_| "OverflowError: port must be 0-65535".to_string())?;
        let listener =
            TcpListener::bind((address.0.as_str(), port)).map_err(|error| error.to_string())?;
        Self::build(listener, bindings)
    }

    pub fn from_listener(listener: TcpListener, bindings: Bindings) -> Result<Self, String> {
        Self::build(listener, bindings)
    }

    fn build(listener: TcpListener, bindings: Bindings) -> Result<Self, String> {
        let local = listener.local_addr().map_err(|error| error.to_string())?;
        let _ = listener.set_nonblocking(true);
        Ok(Self {
            bindings,
            listener,
            accepted: Mutex::new(HashMap::new()),
            server_name: local.ip().to_string(),
            server_port: i64::from(local.port()),
            stop: AtomicBool::new(false),
        })
    }

    pub fn listener(&self) -> Option<&TcpListener> {
        Some(&self.listener)
    }

    pub fn server_address(&self) -> (String, i64) {
        (self.server_name.clone(), self.server_port)
    }

    pub fn accepted_at(&self, connection: u64) -> Option<f64> {
        self.accepted
            .lock()
            .ok()
            .and_then(|map| map.get(&connection).copied())
    }

    fn forget_accepted(&self, connection: u64) {
        if let Ok(mut map) = self.accepted.lock() {
            map.remove(&connection);
        }
    }

    pub fn service_actions(&self) {}

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn server_close(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn serve_forever(self: &Arc<Self>) {
        while !self.stop.load(Ordering::SeqCst) {
            match self.listener.accept() {
                Ok((stream, address)) => {
                    let stamp = monotonic();
                    let connection = stream.as_raw_fd() as u64;
                    if let Ok(mut map) = self.accepted.lock() {
                        map.insert(connection, stamp);
                    }
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs_f64(
                        IDLE_KEEPALIVE_TIMEOUT_SECONDS,
                    )));
                    let server = Arc::clone(self);
                    let _ = std::thread::Builder::new()
                        .name("responses-proxy-connection".to_string())
                        .spawn(move || {
                            if let Ok(mut handler) =
                                Handler::new(server, stream, address, connection, Some(stamp))
                            {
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

pub struct Handler {
    pub server: Arc<ResilientProxyServer>,
    io: Arc<Mutex<ConnectionIo>>,
    client_host: String,
    client_port: u16,
    pub headers: Map<String, Value>,
    pub path: String,
    pub command: String,
    raw_requestline: Vec<u8>,
    handler_counted: bool,
    connection: u64,
    accepted: Option<f64>,
}

impl Handler {
    pub fn new(
        server: Arc<ResilientProxyServer>,
        stream: TcpStream,
        address: SocketAddr,
        connection: u64,
        accepted: Option<f64>,
    ) -> Result<Self, String> {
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
            handler_counted: false,
            connection,
            accepted,
        })
    }

    fn lock_io(&self) -> std::sync::MutexGuard<'_, ConnectionIo> {
        self.io
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn client_address_host(&self) -> String {
        self.client_host.clone()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.iter().find_map(|(key, value)| {
            if key.eq_ignore_ascii_case(name) {
                value.as_str().map(str::to_string)
            } else {
                None
            }
        })
    }

    pub fn version_string(&self) -> String {
        self.server.bindings.server_version.clone()
    }

    fn read_request_line(&mut self) -> Result<Vec<u8>, String> {
        let mut line = Vec::new();
        let read = self.lock_io().read_line(&mut line);
        match read {
            Ok(0) => Ok(Vec::new()),
            Ok(_) => Ok(line),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Err("timeout".to_string())
            }
            Err(_) => Err("client_closed".to_string()),
        }
    }

    fn parse_request(&mut self) -> Result<bool, String> {
        self.headers.clear();
        self.raw_requestline.clear();
        self.lock_io().header_entries.clear();
        let line = self.read_request_line()?;
        if line.is_empty() {
            return Ok(false);
        }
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
        loop {
            let mut header_line = Vec::new();
            let read = self.lock_io().read_line(&mut header_line);
            match read {
                Ok(0) => break,
                Ok(_) => {
                    let header_text = String::from_utf8_lossy(&header_line);
                    let header = header_text.trim_end_matches(['\r', '\n']);
                    if header.is_empty() {
                        break;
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
                Err(_) => {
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
        let _ = openai_responses_proxy_rust_relay::relay::begin_handler();
        self.handler_counted = true;
        self.dispatch();
        if self.handler_counted {
            self.handler_counted = false;
            let _ = openai_responses_proxy_rust_relay::relay::end_handler();
        }
        !self.lock_io().close_connection
    }

    fn handle_connection(&mut self) {
        while self.handle_one_request() {}
    }

    fn dispatch(&mut self) {
        let method = self.command.clone();
        let path = self.path.clone();
        match (method.as_str(), path.as_str()) {
            ("POST", "/control/handoff") => {
                let bindings = self.server.bindings.control.clone();
                let accepted = self.accepted;
                let _ = control::prepare_handoff(self, &bindings, accepted);
            }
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
        let transport = Arc::new(HandlerTransport::new(Arc::clone(&self.io)));
        let transport_id = openai_responses_proxy_rust_relay::relay::transport::register(transport);
        let mut attrs = Map::new();
        attrs.insert(
            "client_address".to_string(),
            json!([self.client_host, self.client_port]),
        );
        attrs.insert("headers".to_string(), Value::Object(self.headers.clone()));
        attrs.insert("path".to_string(), Value::String(self.path.clone()));
        attrs.insert("command".to_string(), Value::String(method.to_string()));
        attrs.insert(
            openai_responses_proxy_rust_relay::relay::transport::HANDLER_TRANSPORT_ATTR.to_string(),
            json!(transport_id),
        );
        let mut handler_value = json!({"$object": "Handler", "attrs": attrs});
        let result =
            openai_responses_proxy_rust_relay::relay::relay(&mut handler_value, method.to_string());
        openai_responses_proxy_rust_relay::relay::transport::unregister(transport_id);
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

    pub fn write_body(&mut self, data: &[u8]) -> Result<(), String> {
        self.lock_io().write(data)
    }

    pub fn flush(&mut self) -> Result<(), String> {
        self.lock_io().flush()
    }

    pub fn send_error(&mut self, status: i64, message: &str) {
        self.lock_io().send_error(status, message);
    }

    pub fn read_body(&mut self, length: usize, timeout: f64) -> Result<Vec<u8>, String> {
        self.lock_io().read_request_body(length, timeout)
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        if self.handler_counted {
            let _ = openai_responses_proxy_rust_relay::relay::end_handler();
        }
        self.server.forget_accepted(self.connection);
    }
}
