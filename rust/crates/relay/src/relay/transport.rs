//! Rust-native transport boundary for the loopback server handler.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::Value;

use super::encoded;

pub const HANDLER_TRANSPORT_ATTR: &str = "$rust_handler_transport";

pub trait DownstreamTransport: Send + Sync {
    fn send_response(&self, status: i64, response_only: bool) -> Result<(), String>;
    fn send_header(&self, name: &str, value: &str) -> Result<(), String>;
    fn end_headers(&self) -> Result<(), String>;
    fn write(&self, data: &[u8]) -> Result<(), String>;
    fn flush(&self) -> Result<(), String>;
    fn set_close(&self);
    fn date_time_string(&self) -> String;
    fn get_timeout(&self) -> Result<Option<f64>, String>;
    fn set_timeout(&self, timeout: Option<f64>) -> Result<(), String>;
    fn read_request_body(&self, length: usize, timeout: f64) -> Result<Vec<u8>, String>;
    fn header_values(&self, name: &str) -> Vec<String>;
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static REGISTRY: LazyLock<Mutex<HashMap<u64, Arc<dyn DownstreamTransport>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn register(transport: Arc<dyn DownstreamTransport>) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut registry) = REGISTRY.lock() {
        registry.insert(id, transport);
    }
    id
}

pub fn unregister(id: u64) {
    if let Ok(mut registry) = REGISTRY.lock() {
        registry.remove(&id);
    }
}

fn transport_id(handler: &Value) -> Option<u64> {
    let value = encoded::get_attr(handler, HANDLER_TRANSPORT_ATTR).ok()?;
    u64::try_from(encoded::as_int(&value)?).ok()
}

pub fn handler_transport(handler: &Value) -> Option<Arc<dyn DownstreamTransport>> {
    let id = transport_id(handler)?;
    REGISTRY.lock().ok()?.get(&id).cloned()
}

pub fn with_transport<R>(
    handler: &Value,
    call: impl FnOnce(&dyn DownstreamTransport) -> Result<R, String>,
) -> Option<Result<R, String>> {
    let id = transport_id(handler)?;
    let transport = REGISTRY
        .lock()
        .ok()
        .and_then(|registry| registry.get(&id).cloned());
    Some(match transport {
        Some(transport) => call(transport.as_ref()),
        None => Err("transport unavailable".to_string()),
    })
}
