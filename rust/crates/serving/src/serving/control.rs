//! Loopback lifecycle HTTP projections, ported from `serving/control.py`.

use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Map, Value};

use super::handoff::protocol::{
    HANDOFF_CONTROL_MAX_BYTES, HANDOFF_CONTROL_RECEIVE_TIMEOUT_SECONDS,
};
use super::handoff::transaction as handoff;
use super::server::Handler;

const MIN_TIMEOUT_SECONDS: f64 = 0.1;
const MAX_TIMEOUT_SECONDS: f64 = 120.0;
const MIN_LEASE_SECONDS: f64 = 1.0;
const MAX_LEASE_SECONDS: f64 = 900.0;

#[derive(Clone)]
pub struct Bindings {
    pub runtime_status: Arc<dyn Fn() -> Map<String, Value> + Send + Sync>,
    pub handoff_context: Arc<dyn Fn() -> handoff::Context + Send + Sync>,
}

fn write_json(
    handler: &mut Handler,
    status: i64,
    payload: &Map<String, Value>,
) -> Result<(), String> {
    let raw = serde_json::to_string(&Value::Object(payload.clone()))
        .map_err(|error| error.to_string())?;
    handler.send_response(status);
    handler.send_header("Content-Type", "application/json");
    handler.send_header("Cache-Control", "no-store");
    handler.send_header("Content-Length", &raw.len().to_string());
    handler.end_headers();
    handler.write_body(raw.as_bytes())
}

/// Port of `send_status` (`serving/control.py:64`).
pub fn send_status(handler: &mut Handler, bindings: &Bindings) -> Result<(), String> {
    let payload = (bindings.runtime_status)();
    write_json(handler, 200, &payload)
}

/// Port of `_bounded_seconds` (`serving/control.py:69`).
pub fn bounded_seconds(value: Option<&Value>, minimum: f64, maximum: f64, default: f64) -> f64 {
    let parsed = match value {
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    match parsed {
        Some(seconds) if seconds.is_finite() => maximum.min(minimum.max(seconds)),
        _ => default,
    }
}

/// Port of `_refusal` (`serving/control.py:83`).
pub fn refusal(failure: &str) -> (i64, &'static str) {
    if failure.contains("HandoffConflictError") {
        (409, "handoff_in_progress")
    } else if failure.contains("HandoffRequestExpiredError") {
        (408, "handoff_request_expired")
    } else {
        (503, "handoff_prepare_failed")
    }
}

fn refusal_payload(error: &str) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert("ok".to_string(), Value::Bool(false));
    payload.insert("error".to_string(), Value::String(error.to_string()));
    payload
}

/// Port of `prepare_handoff` (`serving/control.py:94`).
pub fn prepare_handoff(
    handler: &mut Handler,
    bindings: &Bindings,
    accepted_at: Option<f64>,
) -> Result<(), String> {
    let address = handler.client_address_host();
    let headers_value = Value::Object(handler.headers.clone());
    let local = openai_responses_proxy_rust_relay::relay::is_local_client(address, headers_value)?;
    if !local {
        handler.send_error(
            403,
            "handoff control is available only to a local native controller",
        );
        return Ok(());
    }
    let content_length = match handler
        .header("Content-Length")
        .as_deref()
        .unwrap_or("0")
        .trim()
        .parse::<i64>()
    {
        Ok(value) => value,
        Err(_) => {
            handler.send_error(400, "invalid handoff content length");
            return Ok(());
        }
    };
    if content_length <= 0 {
        handler.send_error(400, "invalid handoff content length");
        return Ok(());
    }
    if content_length > HANDOFF_CONTROL_MAX_BYTES as i64 {
        handler.send_error(413, "handoff request exceeds the control limit");
        return Ok(());
    }
    let raw = match handler.read_body(
        content_length as usize,
        HANDOFF_CONTROL_RECEIVE_TIMEOUT_SECONDS,
    ) {
        Ok(raw) => raw,
        Err(failure) => {
            if failure == "request_body_timeout" {
                handler.send_error(408, "handoff request was not received in time");
            } else {
                handler.send_error(400, "incomplete handoff request");
            }
            return Ok(());
        }
    };
    let request: Value = match serde_json::from_slice(&raw) {
        Ok(value) => value,
        Err(_) => {
            handler.send_error(400, "invalid handoff JSON");
            return Ok(());
        }
    };
    let Value::Object(request) = request else {
        handler.send_error(400, "handoff request must be an object");
        return Ok(());
    };
    let allowed = [
        "transaction_id",
        "release",
        "serving_payload_sha256",
        "release_receipt_sha256",
        "manifest_sha256",
        "timeout_seconds",
        "lease_seconds",
    ];
    if request.keys().any(|key| !allowed.contains(&key.as_str())) {
        handler.send_error(400, "handoff request contains unknown fields");
        return Ok(());
    }
    let mut expected = Map::new();
    for key in [
        "transaction_id",
        "release",
        "serving_payload_sha256",
        "release_receipt_sha256",
        "manifest_sha256",
    ] {
        expected.insert(
            key.to_string(),
            request.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    let context = (bindings.handoff_context)();
    if !handoff::disk_payload_matches_expected(&expected, &context) {
        handler.send_error(
            409,
            "handoff request does not match the current disk payload",
        );
        return Ok(());
    }
    let timeout_seconds = bounded_seconds(
        request.get("timeout_seconds"),
        MIN_TIMEOUT_SECONDS,
        MAX_TIMEOUT_SECONDS,
        handoff::HANDOFF_READY_TIMEOUT_SECONDS,
    );
    let lease_seconds = bounded_seconds(
        request.get("lease_seconds"),
        MIN_LEASE_SECONDS,
        MAX_LEASE_SECONDS,
        handoff::HANDOFF_DEFAULT_LEASE_SECONDS,
    );
    let server = Arc::clone(&handler.server);
    let mut prepared = match handoff::prepare(
        &server,
        &expected,
        &context,
        accepted_at,
        timeout_seconds,
        lease_seconds,
    ) {
        Ok(prepared) => prepared,
        Err(failure) => {
            let (status, error) = refusal(&failure);
            let _ = write_json(handler, status, &refusal_payload(error));
            return Ok(());
        }
    };
    let pid = match prepared.child.runtime_pid() {
        Ok(pid) => pid,
        Err(_) => {
            let (status, error) = match handoff::discard_preparation(Some(&mut prepared.child)) {
                Ok(()) => (503, "handoff_prepare_failed"),
                Err(failure) => refusal(&failure),
            };
            let _ = write_json(handler, status, &refusal_payload(error));
            return Ok(());
        }
    };
    let prepared = Arc::new(Mutex::new(prepared));
    let thread_prepared = Arc::clone(&prepared);
    let thread_server = Arc::clone(&server);
    let thread_context = context.clone();
    let spawned = thread::Builder::new()
        .name("responses-proxy-handoff-commit".to_string())
        .spawn(move || {
            let mut guard = thread_prepared
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let _ = handoff::commit(&thread_server, &mut guard, &thread_context);
        });
    if spawned.is_err() {
        let (status, error) = {
            let mut guard = prepared.lock().unwrap_or_else(|poison| poison.into_inner());
            match handoff::discard_preparation(Some(&mut guard.child)) {
                Ok(()) => (503, "handoff_prepare_failed"),
                Err(failure) => refusal(&failure),
            }
        };
        let _ = write_json(handler, status, &refusal_payload(error));
        return Ok(());
    }
    let mut payload = Map::new();
    payload.insert("ok".to_string(), Value::Bool(true));
    payload.insert("state".to_string(), Value::String("ready".to_string()));
    payload.insert(
        "protocol_version".to_string(),
        Value::from(super::handoff::protocol::HANDOFF_PROTOCOL_VERSION),
    );
    payload.insert("child_pid".to_string(), Value::from(pid));
    payload.insert(
        "transaction_id".to_string(),
        expected
            .get("transaction_id")
            .cloned()
            .unwrap_or(Value::Null),
    );
    let _ = write_json(handler, 202, &payload);
    let _ = handler.flush();
    Ok(())
}
