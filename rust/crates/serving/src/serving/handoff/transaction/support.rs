//! Handoff message and child-cleanup helpers.

use serde_json::Value;

use super::super::super::identity::py_eq;
use super::super::protocol::HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS;
use super::{
    HANDOFF_PROTOCOL_VERSION, HandoffChild, JsonObject, conflict_error, handoff_error, lock_session,
};

fn expected_value<'a>(expected: &'a JsonObject, key: &str) -> &'a Value {
    expected.get(key).unwrap_or(&Value::Null)
}

pub fn control_message(
    message_type: &str,
    expected: &JsonObject,
    include_identity: bool,
) -> JsonObject {
    let mut message = JsonObject::new();
    message.insert("type".to_string(), Value::String(message_type.to_string()));
    message.insert("pid".to_string(), expected_value(expected, "pid").clone());
    message.insert(
        "transaction_id".to_string(),
        expected_value(expected, "transaction_id").clone(),
    );
    if include_identity {
        message.insert(
            "protocol_version".to_string(),
            Value::from(HANDOFF_PROTOCOL_VERSION),
        );
        for key in [
            "release",
            "serving_payload_sha256",
            "release_receipt_sha256",
            "manifest_sha256",
        ] {
            message.insert(key.to_string(), expected_value(expected, key).clone());
        }
    }
    message
}

pub fn expected_serving_health(expected: &JsonObject) -> JsonObject {
    let mut out = JsonObject::new();
    out.insert("pid".to_string(), expected_value(expected, "pid").clone());
    out.insert(
        "handoff_protocol_version".to_string(),
        Value::from(HANDOFF_PROTOCOL_VERSION),
    );
    out.insert(
        "handoff_transaction_id".to_string(),
        expected_value(expected, "transaction_id").clone(),
    );
    out.insert(
        "release".to_string(),
        expected_value(expected, "release").clone(),
    );
    out.insert(
        "serving_payload_sha256".to_string(),
        expected_value(expected, "serving_payload_sha256").clone(),
    );
    out.insert(
        "release_receipt_sha256".to_string(),
        expected_value(expected, "release_receipt_sha256").clone(),
    );
    out.insert(
        "payload_manifest_sha256".to_string(),
        expected_value(expected, "manifest_sha256").clone(),
    );
    out.insert(
        "handoff_state".to_string(),
        Value::String("serving".to_string()),
    );
    out.insert("accepting".to_string(), Value::Bool(true));
    out.insert("draining".to_string(), Value::Bool(false));
    out
}

pub fn maps_equal(left: &JsonObject, right: &JsonObject) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .all(|(key, value)| right.get(key).is_some_and(|other| py_eq(value, other)))
}

pub fn expect_child_phase(
    child: &mut HandoffChild,
    expected: &JsonObject,
    phase: &str,
    timeout_seconds: f64,
) -> Result<(), String> {
    let message = control_message(phase, expected, phase == "ready");
    let received = child.recv_message(timeout_seconds)?;
    if !maps_equal(&received, &message) {
        return Err(handoff_error(&format!(
            "handoff child {} identity mismatch",
            phase.to_uppercase()
        )));
    }
    Ok(())
}

pub fn reset_after_abort() {
    let mut session = lock_session();
    session.state = "idle".to_string();
    session.transaction_id = None;
    session.child_pid = None;
    session.recovering = false;
    session.expected = None;
}

pub fn recover_claimed(child: &mut HandoffChild) -> Result<(), String> {
    match abort(child) {
        Ok(()) => {
            reset_after_abort();
            Ok(())
        }
        Err(failure) => {
            let mut session = lock_session();
            session.recovering = false;
            Err(failure)
        }
    }
}

/// Port of `discard_preparation` (`serving/handoff/transaction.py:238`).
pub fn discard_preparation(child: Option<&mut HandoffChild>) -> Result<(), String> {
    match child {
        Some(child) => {
            {
                let mut session = lock_session();
                if session.recovering {
                    return Err(conflict_error("handoff is already in progress"));
                }
                session.recovering = true;
                session.child_pid = child.runtime_pid().ok();
            }
            recover_claimed(child)
        }
        None => {
            reset_after_abort();
            Ok(())
        }
    }
}

pub fn ignore_failure(result: Result<(), String>) {
    let _ = result;
}

/// Port of `abort` (`serving/handoff/transaction.py:264`).
pub fn abort(child: &mut HandoffChild) -> Result<(), String> {
    let state = {
        let mut session = lock_session();
        let state = session.state.clone();
        if !matches!(state.as_str(), "rolled_back" | "idle") {
            session.state = "aborting".to_string();
        }
        state
    };
    let mut message = JsonObject::new();
    message.insert("type".to_string(), Value::String("abort".to_string()));
    ignore_failure(child.send_message(&message));
    let mut stopped = false;
    for stop in [0, 1] {
        let result = if stop == 0 {
            child.terminate_bounded(HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS)
        } else {
            child.kill_bounded(HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS)
        };
        if let Ok(value) = result {
            stopped = value;
        }
        if stopped {
            break;
        }
    }
    if !stopped {
        return Err(handoff_error("handoff child could not be confirmed exited"));
    }
    let mut session = lock_session();
    if !matches!(state.as_str(), "rolled_back" | "idle") {
        session.state = "rolled_back".to_string();
    }
    Ok(())
}

pub fn is_handoff_error(message: &str) -> bool {
    message.starts_with("openai_responses_proxy_rust.serving.handoff.")
        || message.starts_with("HandoffError")
}

pub fn error_class(message: &str) -> String {
    let kind = message
        .split_once(": ")
        .map(|(kind, _)| kind)
        .unwrap_or(message);
    kind.rsplit('.').next().unwrap_or(kind).to_string()
}
