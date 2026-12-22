//! Loopback HTTP server and route dispatch, ported from `serving/server.py`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::control;
use super::handoff::transaction::monotonic;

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

fn reason_phrase(status: i64) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

pub struct Handler {
    pub server: Arc<ResilientProxyServer>,
    stream: TcpStream,
    reader: BufReader<TcpStream>,
    client_host: String,
    client_port: u16,
    pub headers: Map<String, Value>,
    pub path: String,
    pub command: String,
    raw_requestline: Vec<u8>,
    pub close_connection: bool,
    handler_counted: bool,
    connection: u64,
    accepted: Option<f64>,
    response_status: Option<i64>,
    response_headers: Vec<(String, String)>,
    response_started: bool,
    http_version: String,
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
        Ok(Self {
            server,
            stream,
            reader: BufReader::new(reader_stream),
            client_host: address.ip().to_string(),
            client_port: address.port(),
            headers: Map::new(),
            path: String::new(),
            command: String::new(),
            raw_requestline: Vec::new(),
            close_connection: false,
            handler_counted: false,
            connection,
            accepted,
            response_status: None,
            response_headers: Vec::new(),
            response_started: false,
            http_version: "HTTP/1.1".to_string(),
        })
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
        match self.reader.read_until(b'\n', &mut line) {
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
        self.http_version = version.to_string();
        loop {
            let mut header_line = Vec::new();
            match self.reader.read_until(b'\n', &mut header_line) {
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
                            .entry(name)
                            .or_insert_with(|| Value::String(value));
                    }
                }
                Err(_) => {
                    self.send_error(400, "Bad request syntax");
                    return Ok(false);
                }
            }
        }
        let _ = self.stream.set_read_timeout(None);
        Ok(true)
    }

    fn handle_one_request(&mut self) -> bool {
        self.response_status = None;
        self.response_headers.clear();
        self.response_started = false;
        self.command.clear();
        self.path.clear();
        let _ = self.stream.set_read_timeout(Some(Duration::from_secs_f64(
            IDLE_KEEPALIVE_TIMEOUT_SECONDS,
        )));
        match self.parse_request() {
            Ok(true) => {}
            Ok(false) => return false,
            Err(_) => return false,
        }
        let _ = openai_responses_proxy_relay::relay::begin_handler();
        self.handler_counted = true;
        self.dispatch();
        if self.handler_counted {
            self.handler_counted = false;
            let _ = openai_responses_proxy_relay::relay::end_handler();
        }
        !self.close_connection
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
        let mut attrs = Map::new();
        attrs.insert(
            "client_address".to_string(),
            json!([self.client_host, self.client_port]),
        );
        attrs.insert("headers".to_string(), Value::Object(self.headers.clone()));
        attrs.insert("path".to_string(), Value::String(self.path.clone()));
        attrs.insert("command".to_string(), Value::String(method.to_string()));
        attrs.insert(
            openai_responses_proxy_relay::relay::TRANSPORT_ATTR.to_string(),
            Value::Bool(true),
        );
        let mut handler_value = json!({"$object": "Handler", "attrs": attrs});
        openai_responses_proxy_relay::relay::clear_transport_payload();
        let result =
            openai_responses_proxy_relay::relay::relay(&mut handler_value, method.to_string());
        if result.is_ok() {
            if let Some(payload) = openai_responses_proxy_relay::relay::take_transport_payload() {
                self.write_transport_payload(payload);
            }
        } else if !self.response_started {
            let error = result.err().unwrap_or_default();
            self.send_error(500, &format!("relay unavailable: {error}"));
        }
    }

    fn write_transport_payload(
        &mut self,
        payload: openai_responses_proxy_relay::relay::TransportPayload,
    ) {
        self.send_response(payload.status);
        self.send_header("Content-Type", &payload.content_type);
        if let Some(retry_after) = payload.retry_after.as_deref() {
            self.send_header("Retry-After", retry_after);
        }
        if payload.close {
            self.send_header("Connection", "close");
        }
        self.send_header("Content-Length", &payload.payload.len().to_string());
        self.end_headers();
        let _ = self.write_body(&payload.payload);
        let _ = self.flush();
        if payload.close {
            self.close_connection = true;
        }
    }

    pub fn send_response(&mut self, status: i64) {
        self.response_status = Some(status);
        let server = self.version_string();
        self.send_header("Server", &server);
    }

    pub fn send_header(&mut self, name: &str, value: &str) {
        self.response_headers
            .push((name.to_string(), value.to_string()));
    }

    pub fn end_headers(&mut self) {
        if self.response_started {
            return;
        }
        self.response_started = true;
        let status = self.response_status.unwrap_or(200);
        let mut head = format!(
            "{} {status} {}\r\n",
            self.http_version,
            reason_phrase(status)
        );
        for (name, value) in &self.response_headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let _ = self.stream.write_all(head.as_bytes());
    }

    pub fn write_body(&mut self, data: &[u8]) -> Result<(), String> {
        self.stream
            .write_all(data)
            .map_err(|error| error.to_string())
    }

    pub fn flush(&mut self) -> Result<(), String> {
        self.stream.flush().map_err(|error| error.to_string())
    }

    pub fn send_error(&mut self, status: i64, message: &str) {
        let body = format!("{status} {message}\n");
        self.response_status = None;
        self.response_headers.clear();
        self.response_started = false;
        self.send_response(status);
        self.send_header("Content-Type", "text/plain; charset=utf-8");
        self.send_header("Content-Length", &body.len().to_string());
        self.send_header("Connection", "close");
        self.end_headers();
        let _ = self.write_body(body.as_bytes());
        let _ = self.flush();
        self.close_connection = true;
    }

    pub fn read_body(&mut self, length: usize, timeout: f64) -> Result<Vec<u8>, String> {
        let _ = self
            .stream
            .set_read_timeout(Some(Duration::from_secs_f64(timeout.max(0.001))));
        let mut out = vec![0u8; length];
        let mut offset = 0usize;
        let result = loop {
            if offset == length {
                break Ok(out);
            }
            match self.reader.read(&mut out[offset..]) {
                Ok(0) => break Err("incomplete_request_body".to_string()),
                Ok(read) => offset += read,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break Err("request_body_timeout".to_string());
                }
                Err(_) => break Err("incomplete_request_body".to_string()),
            }
        };
        let _ = self.stream.set_read_timeout(None);
        result
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        if self.handler_counted {
            let _ = openai_responses_proxy_relay::relay::end_handler();
        }
        self.server.forget_accepted(self.connection);
    }
}
