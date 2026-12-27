//! Relay engine: upstream exchange, streaming, recovery, and operational logging.

use crate::runtime::errors;
mod addressing;
mod admission;
mod clock;
mod cooldown;
mod downstream;
mod encoded;
mod exchange;
mod exchange_decision;
mod exchange_recovery;
mod exchange_retry;
mod exchange_state;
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
mod upstream_io;

use serde_json::Value;

pub use downstream::DOWNSTREAM_DEADLINE;

pub fn configure_runtime(source: std::collections::HashMap<String, String>) {
    settings::configure(source);
}

pub fn snapshot() -> Value {
    admission::snapshot()
}

pub fn begin_handler() -> i64 {
    admission::begin_handler()
}

pub fn end_handler() -> i64 {
    admission::end_handler()
}

pub fn relay(
    handler: &mut Value,
    transport: &dyn transport::DownstreamTransport,
    method: String,
) -> errors::Result<()> {
    responses::relay(handler, transport, &method)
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

pub fn resolver_status() -> Value {
    upstream::resolver_status()
}
