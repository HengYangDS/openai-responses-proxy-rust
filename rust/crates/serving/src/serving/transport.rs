//! Shared loopback connection I/O and the relay downstream transport adapter.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use openai_responses_proxy_rust_relay::relay::transport::DownstreamTransport;
use openai_responses_proxy_rust_runtime::errors;

/// Read and discard client bytes until EOF, an error, or 100 ms from entry.
pub(crate) fn drain_unread(stream: &mut TcpStream) {
    let deadline = Instant::now() + Duration::from_millis(100);
    let mut sink = [0u8; 16 * 1024];
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        let _ = stream.set_read_timeout(Some(remaining));
        match stream.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

/// Outcome of reading one line under a byte limit.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineRead {
    /// A line was read, either `\n`-terminated or as an unterminated final line at EOF.
    Line,
    /// The reader ended before any byte of the line.
    Eof,
    /// The line exceeded the byte limit.
    TooLong,
    /// The deadline passed before a line completed.
    Timeout,
    /// The connection failed or was closed.
    Closed,
}

/// Read one `\n`-terminated line, failing with `TooLong` instead of growing past `limit` bytes.
pub fn read_line_bounded<R: BufRead>(
    reader: &mut R,
    line: &mut Vec<u8>,
    limit: usize,
) -> std::io::Result<LineRead> {
    line.clear();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if line.is_empty() {
                LineRead::Eof
            } else {
                LineRead::Line
            });
        }
        let next = available.iter().position(|&byte| byte == b'\n');
        let take = next.map_or(available.len(), |position| position + 1);
        if line.len() + take > limit {
            line.clear();
            return Ok(LineRead::TooLong);
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if next.is_some() {
            return Ok(LineRead::Line);
        }
    }
}

/// Per-connection socket state and response buffering.
#[derive(Debug)]
pub struct ConnectionIo {
    /// The write half of the client socket.
    pub stream: TcpStream,
    /// The buffered read half of the client socket.
    pub reader: BufReader<TcpStream>,
    /// The recorded response status code.
    pub response_status: Option<i64>,
    /// Response headers recorded for the current response.
    pub response_headers: Vec<(String, String)>,
    /// Whether the response head has been written.
    pub response_started: bool,
    /// Whether the connection closes after the response.
    pub close_connection: bool,
    /// The response HTTP version string.
    pub http_version: String,
    /// The write timeout in seconds, if one is set.
    pub timeout: Option<f64>,
    /// Parsed request header name-value entries.
    pub header_entries: Vec<(String, String)>,
    server_version: String,
}

impl ConnectionIo {
    /// Wrap a client stream and reader with the server version banner.
    #[must_use]
    pub fn new(stream: TcpStream, reader: BufReader<TcpStream>, server_version: String) -> Self {
        Self {
            stream,
            reader,
            response_status: None,
            response_headers: Vec::new(),
            response_started: false,
            close_connection: false,
            http_version: "HTTP/1.1".to_string(),
            timeout: None,
            header_entries: Vec::new(),
            server_version,
        }
    }

    /// Clear the recorded response status and headers.
    pub fn reset_response(&mut self) {
        self.response_status = None;
        self.response_headers.clear();
        self.response_started = false;
    }

    /// Set the socket read timeout, or clear it with `None`.
    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> errors::Result<()> {
        self.reader
            .get_ref()
            .set_read_timeout(timeout)
            .map_err(|error| errors::plain(error.to_string()))
    }

    /// Read one line within `limit` bytes before `deadline`.
    pub fn read_line(&mut self, line: &mut Vec<u8>, limit: usize, deadline: Instant) -> LineRead {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero());
        let Some(remaining) = remaining else {
            return LineRead::Timeout;
        };
        if self
            .reader
            .get_ref()
            .set_read_timeout(Some(remaining))
            .is_err()
        {
            return LineRead::Closed;
        }
        match read_line_bounded(&mut self.reader, line, limit) {
            Ok(outcome) => outcome,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                LineRead::Timeout
            }
            Err(_) => LineRead::Closed,
        }
    }

    /// Record the status; `response_only` suppresses the automatic Server and Date headers.
    pub fn send_response(&mut self, status: i64, response_only: bool) {
        self.response_status = Some(status);
        if !response_only {
            self.response_headers
                .push(("Server".to_string(), self.server_version.clone()));
            self.response_headers
                .push(("Date".to_string(), http_date()));
        }
    }

    /// Queue one response header.
    pub fn send_header(&mut self, name: &str, value: &str) {
        self.response_headers
            .push((name.to_string(), value.to_string()));
    }

    /// Write the response head once, using the queued headers.
    pub fn end_headers(&mut self) -> errors::Result<()> {
        if self.response_started {
            return Ok(());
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
        self.write(head.as_bytes())
    }

    /// Write body bytes under the configured write timeout, mapping timeouts and client closes to error classes.
    pub fn write(&mut self, data: &[u8]) -> errors::Result<()> {
        let timeout = self.timeout.map(Duration::from_secs_f64);
        let _ = self.stream.set_write_timeout(timeout);
        match self.stream.write_all(data) {
            Ok(()) => Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Err(errors::labelled(
                    openai_responses_proxy_rust_relay::relay::DOWNSTREAM_DEADLINE,
                    "downstream write deadline expired",
                ))
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                ) =>
            {
                Err(errors::labelled(errors::CLIENT_CLOSED, &error.to_string()))
            }
            Err(error) => Err(errors::labelled(errors::IO, &error.to_string())),
        }
    }

    /// Flush the socket buffer.
    pub fn flush(&mut self) -> errors::Result<()> {
        self.stream
            .flush()
            .map_err(|error| errors::labelled(errors::IO, &error.to_string()))
    }

    /// Write a plain-text error response with `Connection: close` and mark the connection to close.
    pub fn send_error(&mut self, status: i64, message: &str) {
        let body = format!("{status} {message}\n");
        self.reset_response();
        self.send_response(status, false);
        self.send_header("Content-Type", "text/plain; charset=utf-8");
        self.send_header("Content-Length", &body.len().to_string());
        self.send_header("Connection", "close");
        let _ = self.end_headers();
        let _ = self.write(body.as_bytes());
        let _ = self.flush();
        self.close_connection = true;
    }

    /// Flush and half-close the write side, then drain unread client bytes for up to 100 ms
    /// so closing a socket with an unread request body does not send a TCP reset.
    pub fn close_gracefully(&mut self) {
        let _ = self.stream.flush();
        let _ = self.stream.shutdown(Shutdown::Write);
        drain_unread(self.reader.get_mut());
    }

    /// Read exactly `length` request body bytes; `timeout` bounds each read call in seconds.
    pub fn read_request_body(&mut self, length: usize, timeout: f64) -> errors::Result<Vec<u8>> {
        let _ = self
            .reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs_f64(timeout.max(0.001))));
        let mut out = vec![0u8; length];
        let mut offset = 0usize;
        let result = loop {
            if offset == length {
                break Ok(out);
            }
            match self.reader.read(&mut out[offset..]) {
                Ok(0) => break Err(errors::plain("incomplete_request_body")),
                Ok(read) => offset += read,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break Err(errors::plain("request_body_timeout"));
                }
                Err(_) => break Err(errors::plain("incomplete_request_body")),
            }
        };
        let _ = self.reader.get_ref().set_read_timeout(None);
        result
    }

    /// All request header values stored under `name`, matched case-insensitively.
    #[must_use]
    pub fn header_values(&self, name: &str) -> Vec<String> {
        self.header_entries
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
            .collect()
    }
}

/// The relay downstream transport backed by a shared connection.
#[derive(Debug)]
pub struct HandlerTransport {
    /// The shared connection state.
    pub io: Arc<Mutex<ConnectionIo>>,
}

impl HandlerTransport {
    /// Wrap a shared connection as the relay downstream transport.
    pub fn new(io: Arc<Mutex<ConnectionIo>>) -> Self {
        Self { io }
    }

    fn lock(&self) -> MutexGuard<'_, ConnectionIo> {
        self.io
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl DownstreamTransport for HandlerTransport {
    fn send_response(&self, status: i64, response_only: bool) -> errors::Result<()> {
        self.lock().send_response(status, response_only);
        Ok(())
    }

    fn send_header(&self, name: &str, value: &str) -> errors::Result<()> {
        self.lock().send_header(name, value);
        Ok(())
    }

    fn end_headers(&self) -> errors::Result<()> {
        self.lock().end_headers()
    }

    fn write(&self, data: &[u8]) -> errors::Result<()> {
        self.lock().write(data)
    }

    fn flush(&self) -> errors::Result<()> {
        self.lock().flush()
    }

    fn set_close(&self) {
        self.lock().close_connection = true;
    }

    fn date_time_string(&self) -> String {
        http_date()
    }

    fn get_timeout(&self) -> errors::Result<Option<f64>> {
        Ok(self.lock().timeout)
    }

    fn set_timeout(&self, timeout: Option<f64>) -> errors::Result<()> {
        self.lock().timeout = timeout;
        Ok(())
    }

    fn read_request_body(&self, length: usize, timeout: f64) -> errors::Result<Vec<u8>> {
        self.lock().read_request_body(length, timeout)
    }

    fn header_values(&self, name: &str) -> Vec<String> {
        self.lock().header_values(name)
    }
}

fn reason_phrase(status: i64) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

fn http_date() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|delta| delta.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86400);
    let day_seconds = seconds.rem_euclid(86400);
    let hour = day_seconds / 3600;
    let minute = (day_seconds % 3600) / 60;
    let second = day_seconds % 60;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    let weekday = (days + 4).rem_euclid(7) as usize;
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        weekdays[weekday],
        day,
        months[(month - 1) as usize],
        year,
        hour,
        minute,
        second
    )
}
