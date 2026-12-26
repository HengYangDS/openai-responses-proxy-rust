//! Relay engine: upstream exchange, streaming, recovery, and operational logging.

#![forbid(unsafe_code)]

use crate::runtime::errors;
mod addressing;
mod admission;
mod clock;
mod cooldown;
mod downstream;
mod encoded;
mod exchange;
mod exchange_recovery;
mod exchange_retry;
mod operational_log;
mod relay_stream;
mod responses;
mod responses_exchange;
mod settings;
mod sse;
mod telemetry;
#[cfg(test)]
mod tests;
pub mod transport;
mod upstream;
mod upstream_client;
mod upstream_handlers;
mod upstream_idna;
mod upstream_io;

use serde_json::Value;

pub use downstream::DOWNSTREAM_DEADLINE;

pub fn configure_runtime(source: std::collections::HashMap<String, String>) {
    settings::configure(source);
}

pub fn next_request_id() -> errors::Result<i64> {
    Ok(admission::next_request_id())
}

pub fn snapshot() -> errors::Result<Value> {
    Ok(admission::snapshot())
}

pub fn begin_handler() -> errors::Result<i64> {
    Ok(admission::begin_handler())
}

pub fn end_handler() -> errors::Result<i64> {
    Ok(admission::end_handler())
}

pub fn admit_response() -> errors::Result<i64> {
    Ok(admission::admit_response())
}

pub fn release_response() -> errors::Result<i64> {
    Ok(admission::release_response())
}

pub fn is_loopback_client(address: String) -> errors::Result<bool> {
    Ok(admission::is_loopback_client(&address))
}

pub fn is_local_client(address: String, headers: Value) -> errors::Result<bool> {
    admission::is_local_client(&address, &headers)
}

pub fn read_bounded_body(handler: Value, length: i64, timeout: f64) -> errors::Result<Value> {
    admission::read_bounded_body(&handler, length, timeout)
}

pub fn remaining(key: String, now: Option<f64>) -> errors::Result<Value> {
    Ok(cooldown::remaining(&key, now))
}

pub fn retry_after_seconds(headers: Value, now: Option<Value>) -> errors::Result<i64> {
    cooldown::retry_after_seconds(&headers, now.as_ref())
}

pub fn rate_limit_key(origin: String) -> errors::Result<String> {
    Ok(cooldown::rate_limit_key(&origin))
}

pub fn unavailable_key(origin: String) -> errors::Result<String> {
    Ok(cooldown::unavailable_key(&origin))
}

pub fn failure_count_for_test() -> errors::Result<i64> {
    Ok(cooldown::failure_count_for_test())
}

pub fn has_failure_for_test(key: String) -> errors::Result<bool> {
    Ok(cooldown::has_failure_for_test(&key))
}

pub fn end_to_end_fields(headers: Value) -> errors::Result<Vec<Value>> {
    downstream::end_to_end_fields(&headers)
}

pub fn relay_sse(exchange: &mut Value, response: Value) -> errors::Result<()> {
    relay_stream::relay_sse(exchange, response)
}

pub fn send_catalog_failure(
    handler: &mut Value,
    status: i64,
    code: String,
    timeout: f64,
) -> errors::Result<()> {
    downstream::send_catalog_failure(handler, status, &code, timeout)
}

pub fn client_closed(exchange: &mut Value) -> errors::Result<()> {
    downstream::client_closed(exchange)
}

pub fn urlopen_direct(
    request: Value,
    timeout: f64,
    deadline: Option<f64>,
) -> errors::Result<Value> {
    upstream::urlopen_direct(&request, timeout, deadline)
}

pub fn open_readonly(
    url: String,
    method: String,
    headers: Value,
    deadline: f64,
) -> errors::Result<Value> {
    exchange::open_readonly(&url, &method, &headers, deadline)
}

pub fn open_upstream(exchange: Value) -> errors::Result<Option<Value>> {
    exchange::open_upstream(exchange)
}

pub fn safe_request_path(value: String) -> errors::Result<String> {
    Ok(operational_log::safe_request_path(&value))
}

pub fn safe_exception_label(exc: Option<Value>) -> errors::Result<String> {
    Ok(operational_log::safe_exception_label(exc.as_ref()))
}

pub fn safe_exception_context(exc: Option<Value>) -> errors::Result<String> {
    Ok(operational_log::safe_exception_context(exc.as_ref()))
}

pub fn relay(handler: &mut Value, method: String) -> errors::Result<()> {
    responses::relay(handler, &method)
}

pub fn exhausted_payload(attempts: i64) -> errors::Result<Vec<u8>> {
    sse::exhausted_payload(attempts)
}

pub fn classify_upstream_failure(
    status_code: i64,
    payload: Vec<u8>,
    disposition: String,
    exact: bool,
) -> errors::Result<String> {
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
) -> errors::Result<Value> {
    telemetry::status(
        &release,
        serving_payload_sha256.as_deref(),
        release_receipt_sha256.as_deref(),
        &admission,
        &runtime_identity,
        &resolver,
    )
}

pub fn resolver_status() -> errors::Result<Value> {
    Ok(upstream::resolver_status())
}

pub fn resolve(host: String, port: i64, deadline: f64) -> errors::Result<Vec<Value>> {
    upstream::resolve(&host, port, deadline)
}

pub fn deadline_opener(deadline: Value, context: Value) -> errors::Result<Value> {
    Ok(upstream::deadline_opener(&deadline, &context))
}

pub fn header_value(headers: Value, name: String, default: String) -> errors::Result<Value> {
    upstream::header_value(&headers, &name, &default)
}

pub fn read_chunk(
    response: Value,
    deadline: f64,
    max_bytes: i64,
    idle_timeout: Option<f64>,
) -> errors::Result<Vec<u8>> {
    upstream::read_chunk(&response, deadline, max_bytes, idle_timeout)
}

pub fn read_body(response: Value, deadline: f64, max_bytes: i64) -> errors::Result<Vec<u8>> {
    upstream::read_body(&response, deadline, max_bytes)
}
