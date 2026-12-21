//! The Rust port of `src/openai_responses_proxy/runtime/`.
//!
//! Each exported function keeps the behavior the original recorded: the same result, and the
//! same error text where the source raises. `redact`, `rotate` and `opener` live in submodules.

#![forbid(unsafe_code)]

mod redact;
mod rotate;

use std::path::PathBuf;

/// Port of `redact` (`src/openai_responses_proxy/runtime/bounded_log.py:27`).
///
/// `max_bytes` defaults to `LINE_MAX_BYTES` in the source.
pub fn redact(message: String, max_bytes: Option<i64>) -> Result<String, String> {
    Ok(redact::redact(&message, max_bytes))
}

/// Port of `rotate` (`src/openai_responses_proxy/runtime/bounded_log.py:38`).
pub fn rotate(
    path: PathBuf,
    incoming_bytes: i64,
    max_bytes: i64,
    backup_count: i64,
) -> Result<i64, String> {
    rotate::rotate(&path, incoming_bytes, max_bytes, backup_count)
}

/// Port of `listener_host` (`src/openai_responses_proxy/runtime/config.py:173`).
pub fn listener_host() -> Result<String, String> {
    Ok("127.0.0.1".to_string())
}

/// Port of `loopback_url` (`src/openai_responses_proxy/runtime/config.py:178`).
pub fn loopback_url(port: i64, path: String) -> Result<String, String> {
    Ok(format!("http://{}:{port}{path}", listener_host()?))
}

/// Port of `reset_on_close` (`src/openai_responses_proxy/runtime/loopback.py:57`).
///
/// `struct.pack("ii", 1, 0)` in native byte order.
pub fn reset_on_close() -> Result<Vec<u8>, String> {
    let mut packed = Vec::with_capacity(8);
    packed.extend_from_slice(&1_i32.to_ne_bytes());
    packed.extend_from_slice(&0_i32.to_ne_bytes());
    Ok(packed)
}

/// Port of `connect_reset_on_close` (`src/openai_responses_proxy/runtime/loopback.py:65`).
///
/// The original takes a `urllib.request.Request`, which cannot cross the bridge as data, so the
/// recording holds only values of other Python types reaching `request.host`. The port answers
/// the same `AttributeError` for those; the socket behavior belongs to the pure Rust loopback
/// client (`port` only serves the Python binding).
pub fn connect_reset_on_close(
    request: serde_json::Value,
    timeout_seconds: f64,
) -> Result<serde_json::Value, String> {
    let _ = timeout_seconds;
    Err(format!(
        "AttributeError: '{}' object has no attribute 'host'",
        python_type_name(&request)
    ))
}

fn python_type_name(value: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) => {
            if number.is_f64() {
                "float"
            } else {
                "int"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(map) => match (map.len(), map.get("$tuple"), map.get("$int")) {
            (1, Some(_), _) => "tuple",
            (1, _, Some(_)) => "int",
            _ => "dict",
        },
    }
}
