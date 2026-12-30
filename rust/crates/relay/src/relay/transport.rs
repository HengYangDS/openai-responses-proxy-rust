//! Rust-native transport boundary for the loopback server handler.

use openai_responses_proxy_rust_runtime::errors;

pub trait DownstreamTransport: Send + Sync {
    fn send_response(&self, status: i64, response_only: bool) -> errors::Result<()>;
    fn send_header(&self, name: &str, value: &str) -> errors::Result<()>;
    fn end_headers(&self) -> errors::Result<()>;
    fn write(&self, data: &[u8]) -> errors::Result<()>;
    fn flush(&self) -> errors::Result<()>;
    fn set_close(&self);
    fn date_time_string(&self) -> String;
    fn get_timeout(&self) -> errors::Result<Option<f64>>;
    fn set_timeout(&self, timeout: Option<f64>) -> errors::Result<()>;
    fn read_request_body(&self, length: usize, timeout: f64) -> errors::Result<Vec<u8>>;
    fn header_values(&self, name: &str) -> Vec<String>;
}
