//! Loopback lifecycle HTTP projections.

use openai_responses_proxy_rust_runtime::errors;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::server::Handler;

/// Route bindings for the lifecycle HTTP projections.
#[derive(Clone)]
pub struct Bindings {
    /// Builds the runtime status payload returned by the status route.
    pub runtime_status: Arc<dyn Fn() -> Map<String, Value> + Send + Sync>,
}

impl std::fmt::Debug for Bindings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Bindings")
            .field("runtime_status", &"<closure>")
            .finish()
    }
}

fn write_json(
    handler: &mut Handler,
    status: i64,
    payload: &Map<String, Value>,
) -> errors::Result<()> {
    let raw = serde_json::to_string(&Value::Object(payload.clone()))
        .map_err(|error| error.to_string())?;
    handler.send_response(status);
    handler.send_header("Content-Type", "application/json");
    handler.send_header("Cache-Control", "no-store");
    handler.send_header("Content-Length", &raw.len().to_string());
    handler.end_headers();
    handler.write_body(raw.as_bytes())
}

/// Send the runtime status as JSON with status 200 while accepting and 503 otherwise.
pub fn send_status(handler: &mut Handler, bindings: &Bindings) -> errors::Result<()> {
    let payload = (bindings.runtime_status)();
    let accepting = payload.get("accepting") == Some(&Value::Bool(true));
    let status = if !payload.is_empty() && accepting {
        200
    } else {
        503
    };
    write_json(handler, status, &payload)
}
