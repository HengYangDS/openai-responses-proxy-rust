//! Rust-native transport boundary for the loopback server handler.

use openai_responses_proxy_rust_runtime::errors;

/// Response writer handed to the relay handler for one downstream connection.
pub trait DownstreamTransport: Send + Sync {
    /// Start the response with `status`; `response_only` selects response-only framing.
    fn send_response(&self, status: i64, response_only: bool) -> errors::Result<()>;
    /// Append one response header line.
    fn send_header(&self, name: &str, value: &str) -> errors::Result<()>;
    /// Finish the response headers.
    fn end_headers(&self) -> errors::Result<()>;
    /// Write response body bytes.
    fn write(&self, data: &[u8]) -> errors::Result<()>;
    /// Flush buffered response bytes to the client.
    fn flush(&self) -> errors::Result<()>;
    /// Mark the connection to close after this response.
    fn set_close(&self);
    /// The HTTP date header value for this response.
    fn date_time_string(&self) -> String;
    /// The current socket read timeout in seconds, if one is set.
    fn get_timeout(&self) -> errors::Result<Option<f64>>;
    /// Set the socket read timeout in seconds, or clear it with `None`.
    fn set_timeout(&self, timeout: Option<f64>) -> errors::Result<()>;
    /// Read exactly `length` request body bytes, giving up after `timeout` seconds.
    fn read_request_body(&self, length: usize, timeout: f64) -> errors::Result<Vec<u8>>;
    /// All request header values recorded under `name`.
    fn header_values(&self, name: &str) -> Vec<String>;
}
