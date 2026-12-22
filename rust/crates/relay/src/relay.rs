//! The pure Rust port of `src/openai_responses_proxy/relay/`.

#![forbid(unsafe_code)]

mod addressing;
mod admission;
mod clock;
mod cooldown;
mod downstream;
mod exchange;
mod exchange_recovery;
mod exchange_retry;
mod operational_log;
mod pyobj;
mod relay_stream;
mod responses;
mod responses_exchange;
mod settings;
mod sse;
mod telemetry;
#[cfg(test)]
mod tests;
mod upstream;
mod upstream_handlers;
mod upstream_idna;
mod upstream_io;

use serde_json::Value;

pub const TRANSPORT_ATTR: &str = downstream::TRANSPORT_ATTR;
pub use downstream::TransportPayload;

pub fn clear_transport_payload() {
    downstream::clear_transport_payload();
}

pub fn take_transport_payload() -> Option<TransportPayload> {
    downstream::take_transport_payload()
}

pub fn configure_runtime(source: std::collections::HashMap<String, String>) {
    settings::configure(source);
}

pub fn next_request_id() -> Result<i64, String> {
    Ok(admission::next_request_id())
}

pub fn snapshot() -> Result<Value, String> {
    Ok(admission::snapshot())
}

pub fn response_gate_lock() -> Result<Value, String> {
    Ok(admission::response_gate_lock())
}

pub fn active_responses() -> Result<i64, String> {
    Ok(admission::active_responses())
}

pub fn active_handlers() -> Result<i64, String> {
    Ok(admission::active_handlers())
}

pub fn begin_handler() -> Result<i64, String> {
    Ok(admission::begin_handler())
}

pub fn end_handler() -> Result<i64, String> {
    Ok(admission::end_handler())
}

pub fn admit_response() -> Result<i64, String> {
    Ok(admission::admit_response())
}

pub fn release_response() -> Result<i64, String> {
    Ok(admission::release_response())
}

pub fn is_loopback_client(address: String) -> Result<bool, String> {
    Ok(admission::is_loopback_client(&address))
}

pub fn is_local_client(address: String, headers: Value) -> Result<bool, String> {
    admission::is_local_client(&address, &headers)
}

pub fn read_bounded_body(handler: Value, length: i64, timeout: f64) -> Result<Value, String> {
    admission::read_bounded_body(&handler, length, timeout)
}

pub fn remaining(key: String, now: Option<f64>) -> Result<Value, String> {
    Ok(cooldown::remaining(&key, now))
}

pub fn retry_after_seconds(headers: Value, now: Option<Value>) -> Result<i64, String> {
    cooldown::retry_after_seconds(&headers, now.as_ref())
}

pub fn rate_limit_key(origin: String) -> Result<String, String> {
    Ok(cooldown::rate_limit_key(&origin))
}

pub fn unavailable_key(origin: String) -> Result<String, String> {
    Ok(cooldown::unavailable_key(&origin))
}

pub fn failure_count_for_test() -> Result<i64, String> {
    Ok(cooldown::failure_count_for_test())
}

pub fn has_failure_for_test(key: String) -> Result<bool, String> {
    Ok(cooldown::has_failure_for_test(&key))
}

pub fn end_to_end_fields(headers: Value) -> Result<Vec<Value>, String> {
    downstream::end_to_end_fields(&headers)
}

pub fn relay_sse(exchange: &mut Value, response: Value) -> Result<(), String> {
    relay_stream::relay_sse(exchange, response)
}

pub fn send_catalog_failure(
    handler: &mut Value,
    status: i64,
    code: String,
    timeout: f64,
) -> Result<(), String> {
    downstream::send_catalog_failure(handler, status, &code, timeout)
}

pub fn client_closed(exchange: &mut Value) -> Result<(), String> {
    downstream::client_closed(exchange)
}

pub fn urlopen_direct(
    request: Value,
    timeout: f64,
    deadline: Option<f64>,
) -> Result<Value, String> {
    upstream::urlopen_direct(&request, timeout, deadline)
}

pub fn open_readonly(
    url: String,
    method: String,
    headers: Value,
    deadline: f64,
) -> Result<Value, String> {
    exchange::open_readonly(&url, &method, &headers, deadline)
}

pub fn open_upstream(exchange: Value) -> Result<Option<Value>, String> {
    exchange::open_upstream(exchange)
}

pub fn safe_request_path(value: String) -> Result<String, String> {
    Ok(operational_log::safe_request_path(&value))
}

pub fn safe_exception_label(exc: Option<Value>) -> Result<String, String> {
    Ok(operational_log::safe_exception_label(exc.as_ref()))
}

pub fn safe_exception_context(exc: Option<Value>) -> Result<String, String> {
    Ok(operational_log::safe_exception_context(exc.as_ref()))
}

pub fn relay(handler: &mut Value, method: String) -> Result<(), String> {
    responses::relay(handler, &method)
}

pub fn exhausted_payload(attempts: i64) -> Result<Vec<u8>, String> {
    sse::exhausted_payload(attempts)
}

pub fn classify_upstream_failure(
    status_code: i64,
    payload: Vec<u8>,
    disposition: String,
    exact: bool,
) -> Result<String, String> {
    Ok(telemetry::classify_upstream_failure(
        status_code,
        &payload,
        &disposition,
        exact,
    ))
}

pub fn status(
    release: String,
    serving_payload_sha256: Option<String>,
    release_receipt_sha256: Option<String>,
    admission: Value,
    runtime_identity: Value,
    resolver: Value,
) -> Result<Value, String> {
    telemetry::status(
        &release,
        serving_payload_sha256.as_deref(),
        release_receipt_sha256.as_deref(),
        &admission,
        &runtime_identity,
        &resolver,
    )
}

pub fn resolver_status() -> Result<Value, String> {
    Ok(upstream::resolver_status())
}

pub fn resolve(host: String, port: i64, deadline: f64) -> Result<Vec<Value>, String> {
    upstream::resolve(&host, port, deadline)
}

pub fn deadline_opener(deadline: Value, context: Value) -> Result<Value, String> {
    Ok(upstream::deadline_opener(&deadline, &context))
}

pub fn header_value(headers: Value, name: String, default: String) -> Result<Value, String> {
    upstream::header_value(&headers, &name, &default)
}

pub fn read_chunk(
    response: Value,
    deadline: f64,
    max_bytes: i64,
    idle_timeout: Option<f64>,
) -> Result<Vec<u8>, String> {
    upstream::read_chunk(&response, deadline, max_bytes, idle_timeout)
}

pub fn read_body(response: Value, deadline: f64, max_bytes: i64) -> Result<Vec<u8>, String> {
    upstream::read_body(&response, deadline, max_bytes)
}
