//! Controller-side transport and proof for protocol-v2 rolling handoff, ported from
//! `deployment/handoff.py`.

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::digest;
use openai_responses_proxy_rust_serving::serving::handoff::transaction as handoff_transaction;

use super::py;

pub const HANDOFF_PROTOCOL_VERSION: i64 = 2;
pub const RUNTIME_DIGEST_FIELDS: [&str; 3] = [
    "serving_payload_sha256",
    "release_receipt_sha256",
    "payload_manifest_sha256",
];
pub const RUNTIME_IDENTITY_FIELDS: [&str; 4] = [
    "release",
    "serving_payload_sha256",
    "release_receipt_sha256",
    "payload_manifest_sha256",
];

/// Port of `fields_match` (`deployment/handoff.py:99`).
pub fn fields_match(actual: &Value, expected: &Value) -> Result<bool, String> {
    let Some(expected_map) = py::dict_view(expected) else {
        return Err(py::attribute_error(expected, "items"));
    };
    let Some(actual_map) = py::dict_view(actual) else {
        if expected_map.is_empty() {
            return Ok(true);
        }
        return Err(py::attribute_error(actual, "get"));
    };
    for (field, value) in expected_map {
        let present = actual_map.get(field).cloned().unwrap_or(Value::Null);
        if !py::py_eq(&present, value) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Port of `positive_int` (`deployment/handoff.py:104`).
pub fn positive_int(value: &Value) -> bool {
    match value {
        Value::Number(number) if !number.is_f64() => {
            number.as_i64().is_some_and(|inner| inner > 0)
                || number.as_u64().is_some_and(|inner| inner > 0)
        }
        _ => false,
    }
}

/// Port of `carried_timeout_seconds` (`deployment/handoff.py:240`).
pub fn carried_timeout_seconds(timeout_seconds: f64) -> Result<i64, String> {
    if timeout_seconds.is_nan() {
        return Err("ValueError: cannot convert float NaN to integer".to_string());
    }
    if timeout_seconds.is_infinite() {
        return Err("OverflowError: cannot convert float infinity to integer".to_string());
    }
    let truncated = timeout_seconds.trunc();
    if truncated < 1.0 {
        return Ok(1);
    }
    if truncated > 120.0 {
        return Ok(120);
    }
    Ok(truncated as i64)
}

fn available_transaction(state: Option<&Value>, transaction_id: Option<&Value>) -> bool {
    let state_text = state.and_then(Value::as_str);
    if state_text == Some("idle") {
        return transaction_id.is_none_or(Value::is_null);
    }
    if state_text != Some("finalized") {
        return false;
    }
    transaction_id
        .and_then(Value::as_str)
        .is_some_and(|text| !text.is_empty())
}

fn identity_is_valid(runtime: &Value) -> Result<bool, String> {
    let Some(map) = py::dict_view(runtime) else {
        return Ok(false);
    };
    let digests_valid = RUNTIME_DIGEST_FIELDS
        .iter()
        .all(|field| map.get(*field).map(digest::is_sha256).unwrap_or(false));
    let pid = map.get("pid").cloned().unwrap_or(Value::Null);
    let release = map.get("release").cloned().unwrap_or(Value::Null);
    let release_valid = matches!(&release, Value::String(text) if !text.is_empty());
    let expected = json!({
        "handoff_protocol_version": HANDOFF_PROTOCOL_VERSION,
        "accepting": true,
        "draining": false,
    });
    if !(positive_int(&pid) && release_valid && digests_valid && fields_match(runtime, &expected)?)
    {
        return Ok(false);
    }
    Ok(available_transaction(
        map.get("handoff_state"),
        map.get("handoff_transaction_id"),
    ))
}

/// Port of `runtime_supports_handoff` (`deployment/strategy.py:49`).
pub fn runtime_supports_handoff(runtime: Option<&Value>) -> Result<bool, String> {
    let Some(runtime) = runtime else {
        return Ok(false);
    };
    if py::dict_view(runtime).is_none() || !identity_is_valid(runtime)? {
        return Ok(false);
    }
    let Some(map) = py::dict_view(runtime) else {
        return Ok(false);
    };
    let Some(Value::Array(capabilities)) = map.get("handoff_capabilities") else {
        return Ok(false);
    };
    if !capabilities.iter().all(Value::is_string) {
        return Ok(false);
    }
    let mut selected = false;
    let mut admission = false;
    for capability in capabilities {
        if capability
            .as_str()
            .is_some_and(|text| text == handoff_transaction::SELECTED_GENERATION_HANDOFF_CAPABILITY)
        {
            selected = true;
        }
        if capability.as_str().is_some_and(|text| {
            text == handoff_transaction::ADMISSION_PRESERVING_HANDOFF_CAPABILITY
        }) {
            admission = true;
        }
    }
    Ok(selected && admission)
}

#[allow(dead_code)]
fn _keep_map(_: Map<String, Value>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_match_uses_python_equality() {
        assert!(fields_match(&json!({"a": true}), &json!({"a": 1})).unwrap());
        assert!(fields_match(&json!({"a": 1.0}), &json!({"a": 1})).unwrap());
        assert!(!fields_match(&json!({"a": "1"}), &json!({"a": 1})).unwrap());
        assert!(fields_match(&json!(1), &json!({})).unwrap());
        assert_eq!(
            fields_match(&json!(0), &json!({"a": 1})).unwrap_err(),
            "AttributeError: 'int' object has no attribute 'get'"
        );
    }

    #[test]
    fn carried_timeout_rejects_non_finite_values() {
        assert_eq!(carried_timeout_seconds(30.9).unwrap(), 30);
        assert_eq!(carried_timeout_seconds(0.5).unwrap(), 1);
        assert_eq!(carried_timeout_seconds(121.0).unwrap(), 120);
        assert_eq!(
            carried_timeout_seconds(f64::NAN).unwrap_err(),
            "ValueError: cannot convert float NaN to integer"
        );
    }
}
