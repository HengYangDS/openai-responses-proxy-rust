//! The Rust port of `src/openai_responses_proxy/protocol/recovery/`.
//!
//! Recovery is pure request policy: it admits only the observed validation and capacity
//! failures, and each fallback is a strictly smaller request-local projection that preserves
//! the latest user turn and complete tool call/output relationships.

#![forbid(unsafe_code)]

mod deps;
mod diagnostic;
mod execution;
pub mod input;
mod json;

use serde_json::Value;

/// Port of `retry_disposition` (`src/openai_responses_proxy/protocol/recovery/execution.py:56`).
pub fn retry_disposition(code: i64, err_body: Vec<u8>) -> Result<String, String> {
    Ok(execution::retry_disposition(code, &err_body))
}

/// Port of `exhausted_payload` (`src/openai_responses_proxy/protocol/recovery/execution.py:95`).
pub fn exhausted_payload(attempts: i64) -> Result<Vec<u8>, String> {
    crate::protocol::error_payload(
        "Upstream rejected bounded Responses recovery; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "response_failed_recovery_exhausted".to_string(),
        None,
        Some(attempts),
    )
}

/// Port of `compact_request` (`src/openai_responses_proxy/protocol/recovery/execution.py:105`).
///
/// `input_dependencies` defaults to `None` in the source.
///
/// `prompt_cache_key_removed` defaults to `None` in the source.
pub fn compact_request(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> Result<Value, String> {
    execution::compact_request(&raw, budget, input_dependencies, prompt_cache_key_removed)
}

/// Port of `recover_dialogue` (`src/openai_responses_proxy/protocol/recovery/execution.py:169`).
///
/// `input_dependencies` defaults to `None` in the source.
///
/// `prompt_cache_key_removed` defaults to `None` in the source.
pub fn recover_dialogue(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> Result<Value, String> {
    execution::recover_dialogue(&raw, budget, input_dependencies, prompt_cache_key_removed)
}

/// Port of `is_exact_validation_error` (`src/openai_responses_proxy/protocol/recovery/input.py:90`).
pub fn is_exact_validation_error(status_code: i64, error_body: Vec<u8>) -> Result<bool, String> {
    Ok(execution::is_exact_validation_error(
        status_code,
        &error_body,
    ))
}

/// Port of `format_diagnostic` (`src/openai_responses_proxy/protocol/recovery/input.py:128`).
pub fn format_diagnostic(diagnostic: Value) -> Result<String, String> {
    diagnostic::format_diagnostic(&diagnostic)
}

/// Port of `diagnose` (`src/openai_responses_proxy/protocol/recovery/input.py:103`).
pub fn diagnose(raw: Vec<u8>) -> Value {
    input::diagnose(&raw).to_value()
}

/// Port of `build_recovery` (`src/openai_responses_proxy/protocol/recovery/input.py:141`).
///
/// Returns `(recovery, metrics)` as the bridge encodes the original tuple; the updated
/// dependencies are available from `input::build_recovery`.
pub fn build_recovery(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> Result<Value, String> {
    let out = input::build_recovery(&raw, budget, input_dependencies, prompt_cache_key_removed)?;
    let recovery = match out.recovery {
        Some(bytes) => json::bytes_value(&bytes),
        None => Value::Null,
    };
    let metrics = match out.metrics {
        Some(metrics) => metrics.to_value(),
        None => Value::Null,
    };
    Ok(serde_json::json!({"$tuple": [recovery, metrics]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn float_repr_matches_python() {
        assert_eq!(json::py_float_repr(1.0), "1.0");
        assert_eq!(json::py_float_repr(-0.0), "-0.0");
        assert_eq!(json::py_float_repr(1e16), "1e+16");
        assert_eq!(json::py_float_repr(1e15), "1000000000000000.0");
        assert_eq!(json::py_float_repr(1e-4), "0.0001");
        assert_eq!(json::py_float_repr(1e-5), "1e-05");
        assert_eq!(json::py_float_repr(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(json::py_float_repr(1.5e-7), "1.5e-07");
    }

    #[test]
    fn compact_request_returns_none_for_tiny_requests() {
        let out = compact_request(b"{}".to_vec(), 10, None, None).unwrap();
        assert_eq!(out, json!({"$tuple": [null, null]}));
    }

    #[test]
    fn retry_disposition_classifies_known_failures() {
        assert_eq!(retry_disposition(503, vec![]).unwrap(), "full");
        let capacity = br#"{"error":{"type":"invalid_request_error","code":"validation_error","param":"","message":"Input is too long (request id: abc-123)"}}"#;
        assert_eq!(
            retry_disposition(400, capacity.to_vec()).unwrap(),
            "capacity"
        );
        let invalid_payload = br#"{"error":{"code":"invalid_payload"}}"#;
        assert_eq!(
            retry_disposition(400, invalid_payload.to_vec()).unwrap(),
            ""
        );
        assert_eq!(retry_disposition(400, b"not json".to_vec()).unwrap(), "");
    }

    #[test]
    fn exact_validation_error_requires_every_field() {
        let body = br#"{"error":{"message":"invalid request body: Invalid 'input': value did not match any expected variant","type":"invalid_request_error","param":"","code":"validation_error"}}"#;
        assert!(is_exact_validation_error(400, body.to_vec()).unwrap());
        assert!(!is_exact_validation_error(401, body.to_vec()).unwrap());
        let extra = br#"{"error":{"message":"invalid request body: Invalid 'input': value did not match any expected variant","type":"invalid_request_error","param":"","code":"validation_error","x":1}}"#;
        assert!(!is_exact_validation_error(400, extra.to_vec()).unwrap());
    }

    #[test]
    fn exhausted_payload_is_the_terminal_error() {
        let out = exhausted_payload(3).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            r#"{"error":{"message":"Upstream rejected bounded Responses recovery; retry the turn","type":"upstream_unavailable","code":"response_failed_recovery_exhausted","attempts":3}}"#
        );
    }

    #[test]
    fn recover_dialogue_keeps_current_turn_and_reports_metrics() {
        let old = "x".repeat(120);
        let raw = format!(
            r#"{{"model":"gpt-5","store":false,"input":[{{"type":"message","role":"system","content":"sys"}},{{"type":"message","role":"user","content":"{old}"}},{{"type":"message","role":"assistant","content":"{old} answer"}},{{"type":"message","role":"user","content":"new"}}]}}"#
        )
        .into_bytes();
        let out = recover_dialogue(raw.clone(), 10000, None, None).unwrap();
        let parts = out["$tuple"].as_array().unwrap();
        let body = parts[0]["$bytes"].as_array().unwrap();
        let text: String = body
            .iter()
            .map(|v| v.as_u64().unwrap() as u8 as char)
            .collect();
        assert!(text.contains("new"));
        assert!(!text.contains("old answer"));
        assert_eq!(parts[1]["original_bytes"], json!(raw.len() as i64));
        assert_eq!(parts[1]["retained_messages"], json!(2));
        assert_eq!(parts[1]["dropped_input_items"], json!(2));
    }

    #[test]
    fn invalid_dependencies_raise_attribute_error_at_access() {
        let with_system = br#"{"input":[{"type":"message","role":"system","content":"s"},{"type":"message","role":"user","content":"b"}]}"#;
        let plain = json!({"edges": [], "required": []});
        let err =
            compact_request(with_system.to_vec(), 10, Some(plain.clone()), Some(true)).unwrap_err();
        assert_eq!(
            err,
            "AttributeError: 'dict' object has no attribute 'allows'"
        );
        let raw = br#"{"input":[{"type":"message","role":"user","content":"a"},{"type":"message","role":"user","content":"b"}]}"#;
        let err = recover_dialogue(raw.to_vec(), 10, Some(plain), Some(true)).unwrap_err();
        assert_eq!(
            err,
            "AttributeError: 'dict' object has no attribute 'required'"
        );
    }

    #[test]
    fn format_diagnostic_renders_fields_and_truncates() {
        let diagnostic = json!({"$object": "InputDiagnostic", "attrs": {
            "input_items_bucket": "2-4", "item_types": {"message": "1", "tool": "5-16"}, "content_types": {},
            "matched_pairs": true, "unmatched_calls": false, "unmatched_outputs": false, "outputs_before_calls": false,
            "duplicate_calls": false, "duplicate_outputs": false, "missing_call_ids": false, "mismatched_output_types": false,
            "first_incompatible_reason": "", "shape_sha256": "abc"}});
        let expected = "input_items_bucket=2-4 item_types=message:1,tool:5-16 content_types=- matched_pairs=present unmatched_calls=absent unmatched_outputs=absent outputs_before_calls=absent duplicate_calls=absent duplicate_outputs=absent missing_call_ids=absent mismatched_output_types=absent first_incompatible_reason=- shape_sha256=abc";
        assert_eq!(format_diagnostic(diagnostic).unwrap(), expected);
        let err = format_diagnostic(json!({})).unwrap_err();
        assert_eq!(
            err,
            "AttributeError: 'dict' object has no attribute 'input_items_bucket'"
        );
    }
}
