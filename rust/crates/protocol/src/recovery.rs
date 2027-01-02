//! Request recovery: envelope sanitizing, compaction, and dialogue fallback.
//!
//! Recovery is pure request policy: it admits only the observed validation and capacity
//! failures, and each fallback is a strictly smaller request-local projection that preserves
//! the latest user turn and complete tool call/output relationships.

use openai_responses_proxy_rust_runtime::errors;
mod deps;
mod diagnostic;
mod execution;
pub mod input;
mod json;

use serde_json::Value;

/// The retry disposition for an upstream status and error body.
#[must_use]
pub fn retry_disposition(code: i64, err_body: Vec<u8>) -> String {
    execution::retry_disposition(code, &err_body)
}

/// Compact old input while retaining the current turn; `None` derives `input_dependencies`
/// and `prompt_cache_key_removed` from the request.
pub fn compact_request(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Value> {
    execution::compact_request(&raw, budget, input_dependencies, prompt_cache_key_removed)
}

/// Recover the current turn within the failure budget; `None` derives `input_dependencies`
/// and `prompt_cache_key_removed` from the request.
pub fn recover_dialogue(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Value> {
    execution::recover_dialogue(&raw, budget, input_dependencies, prompt_cache_key_removed)
}

/// Whether a 400 response is the exact validation error that the recovery policy admits.
#[must_use]
pub fn is_exact_validation_error(status_code: i64, error_body: Vec<u8>) -> bool {
    execution::is_exact_validation_error(status_code, &error_body)
}

/// Report the projection rejection reason and content-free input shape of a request as an encoded diagnostic.
#[must_use]
pub fn diagnose(raw: Vec<u8>) -> Value {
    input::diagnose(&raw).to_value()
}

///
/// Returns `(recovery, metrics)` in encoded form; the updated dependencies are available
/// from `input::build_recovery`.
pub fn build_recovery(
    raw: Vec<u8>,
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Value> {
    let out = input::build_recovery(&raw, budget, input_dependencies, prompt_cache_key_removed)?;
    let recovery = match out.recovery {
        Some(bytes) => json::bytes_value(&bytes),
        None => Value::Null,
    };
    let metrics = match out.metrics {
        Some(metrics) => metrics.to_value(),
        None => Value::Null,
    };
    Ok(openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![recovery, metrics]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn float_repr_is_shortest_round_trip() {
        assert_eq!(json::float_repr(1.0), "1.0");
        assert_eq!(json::float_repr(-0.0), "-0.0");
        assert_eq!(json::float_repr(1e16), "1e+16");
        assert_eq!(json::float_repr(1e15), "1000000000000000.0");
        assert_eq!(json::float_repr(1e-4), "0.0001");
        assert_eq!(json::float_repr(1e-5), "1e-05");
        assert_eq!(json::float_repr(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(json::float_repr(1.5e-7), "1.5e-07");
    }

    #[test]
    fn compact_request_returns_none_for_tiny_requests() {
        let out = compact_request(b"{}".to_vec(), 10, None, None).unwrap();
        assert_eq!(out, json!({"$tuple": [null, null]}));
    }

    #[test]
    fn retry_disposition_classifies_known_failures() {
        assert_eq!(retry_disposition(503, vec![]), "full");
        let capacity = br#"{"error":{"type":"invalid_request_error","code":"validation_error","param":"","message":"Input is too long (request id: abc-123)"}}"#;
        assert_eq!(retry_disposition(400, capacity.to_vec()), "capacity");
        let invalid_payload = br#"{"error":{"code":"invalid_payload"}}"#;
        assert_eq!(retry_disposition(400, invalid_payload.to_vec()), "");
        assert_eq!(retry_disposition(400, b"not json".to_vec()), "");
    }

    #[test]
    fn exact_validation_error_requires_every_field() {
        let body = br#"{"error":{"message":"invalid request body: Invalid 'input': value did not match any expected variant","type":"invalid_request_error","param":"","code":"validation_error"}}"#;
        assert!(is_exact_validation_error(400, body.to_vec()));
        assert!(!is_exact_validation_error(401, body.to_vec()));
        let extra = br#"{"error":{"message":"invalid request body: Invalid 'input': value did not match any expected variant","type":"invalid_request_error","param":"","code":"validation_error","x":1}}"#;
        assert!(!is_exact_validation_error(400, extra.to_vec()));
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
            "MissingAttributeError: value of type 'object' has no attribute 'allows'"
        );
        let raw = br#"{"input":[{"type":"message","role":"user","content":"a"},{"type":"message","role":"user","content":"b"}]}"#;
        let err = recover_dialogue(raw.to_vec(), 10, Some(plain), Some(true)).unwrap_err();
        assert_eq!(
            err,
            "MissingAttributeError: value of type 'object' has no attribute 'required'"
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
        assert_eq!(
            diagnostic::format_diagnostic(&diagnostic).unwrap(),
            expected
        );
        let err = diagnostic::format_diagnostic(&json!({})).unwrap_err();
        assert_eq!(
            err,
            "MissingAttributeError: value of type 'object' has no attribute 'input_items_bucket'"
        );
    }

    #[test]
    fn sanitize_projects_a_portable_request() {
        let raw = br#"{"model":"gpt-5","store":true,"previous_response_id":"resp_1","conversation":"conv_1","prompt_cache_key":"key","include":["reasoning.encrypted_content","message.input_image.file_id"],"input":[{"type":"message","role":"user","content":"hi"}]}"#;
        let out = execution::sanitize(raw);
        let body = out.body.expect("valid request keeps a body");
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["store"], json!(false));
        for key in ["previous_response_id", "conversation", "prompt_cache_key"] {
            assert!(value.get(key).is_none(), "{key} must be removed");
        }
        assert_eq!(value["include"], json!(["message.input_image.file_id"]));
        assert_eq!(value["input"][0]["content"], json!("hi"));
    }

    #[test]
    fn sanitize_carries_tool_dependencies() {
        let raw = br#"{"input":[{"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{}"},{"type":"function_call_output","call_id":"call_1","output":"ok"}]}"#;
        let out = execution::sanitize(raw);
        assert!(out.body.is_some());
        assert_eq!(
            out.input_dependencies,
            json!({"$object": "InputDependencies", "attrs": {"edges": [{"$tuple": [1, 0]}], "required": {"$set": []}}})
        );
    }

    #[test]
    fn sanitize_refuses_malformed_requests_without_a_body() {
        let cases: &[&[u8]] = &[
            b"not json",
            b"[]",
            br#"{"include":1}"#,
            br#"{"include":[1]}"#,
            br#"{"input":""}"#,
            br#"{"input":1}"#,
            br#"{"input":[{"type":"computer_call"}]}"#,
            b"{}",
        ];
        for raw in cases {
            let out = execution::sanitize(raw);
            assert!(
                out.body.is_none(),
                "case {:?} must be refused",
                String::from_utf8_lossy(raw)
            );
            assert_eq!(
                out.input_dependencies,
                json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": []}}})
            );
        }
    }

    fn tuple_bytes(value: &Value) -> Vec<u8> {
        value["$bytes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| byte.as_u64().unwrap() as u8)
            .collect()
    }

    fn compaction_body(old: &str) -> Vec<u8> {
        format!(
            r#"{{"model":"m","store":false,"input":[{{"type":"message","role":"system","content":"sys"}},{{"type":"message","role":"user","content":"{old}"}},{{"type":"message","role":"assistant","content":"{old} answer"}},{{"type":"agent_message","author":"a","recipient":"b","content":"note"}},{{"type":"message","role":"user","content":"new"}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn compact_request_returns_remapped_dependencies() {
        let raw = br#"{"model":"m","store":false,"input":[{"type":"message","role":"user","content":"old1"},{"type":"message","role":"assistant","content":"old2"},{"type":"agent_message","author":"a","recipient":"b","content":"note"},{"type":"message","role":"user","content":"new"},{"type":"function_call","call_id":"c1","name":"f","arguments":"{}"},{"type":"function_call_output","call_id":"c1","output":"ok"}]}"#.to_vec();
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [{"$tuple": [5, 4]}], "required": {"$set": [2]}}});
        let out = compact_request(raw, 100000, Some(deps), None).unwrap();
        let parts = out["$tuple"].as_array().unwrap();
        assert_eq!(parts.len(), 3, "{out}");
        assert_eq!(parts[2]["$object"], json!("InputDependencies"));
        assert_eq!(parts[2]["attrs"]["required"]["$set"], json!([0]));
        assert_eq!(parts[2]["attrs"]["edges"], json!([{"$tuple": [3, 2]}]));
    }

    #[test]
    fn compact_request_returns_remapped_dependencies_within_budget() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": [3]}}});
        let out = compact_request(raw, 10000, Some(deps), None).unwrap();
        let parts = out["$tuple"].as_array().unwrap();
        assert_eq!(parts.len(), 3, "{out}");
        assert_eq!(parts[2]["attrs"]["required"]["$set"], json!([1]));
        assert!(parts[1].get("budget_met").is_none(), "{}", parts[1]);
    }

    #[test]
    fn recover_dialogue_returns_remapped_dependencies() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": [3]}}});
        let out = recover_dialogue(raw, 10000, Some(deps), None).unwrap();
        let parts = out["$tuple"].as_array().unwrap();
        assert_eq!(parts.len(), 3, "{out}");
        assert_eq!(parts[2]["$object"], json!("InputDependencies"));
        assert_eq!(parts[2]["attrs"]["required"]["$set"], json!([1]));
    }

    #[test]
    fn recovery_rejects_out_of_range_dependencies() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": [99]}}});
        let err = recover_dialogue(raw, 10000, Some(deps), None).unwrap_err();
        assert_eq!(err, "IndexOutOfRangeError: index out of range");
    }

    #[test]
    fn recover_dialogue_and_build_recovery_agree() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": [3]}}});
        let bounded = 10000_i64.min(raw.len() as i64 / 2);
        let refused = recover_dialogue(raw.clone(), 10000, Some(deps.clone()), None).unwrap();
        let built = build_recovery(raw.clone(), bounded, Some(deps.clone()), None).unwrap();
        assert_eq!(built["$tuple"][0], refused["$tuple"][0], "recovery differs");
        for key in [
            "original_bytes",
            "recovery_bytes",
            "retained_messages",
            "dropped_input_items",
            "prompt_cache_key_removed",
        ] {
            assert_eq!(
                built["$tuple"][1]["attrs"][key], refused["$tuple"][1][key],
                "metric {key} differs"
            );
        }
        let recovered_again = input::build_recovery(&raw, bounded, Some(deps), None).unwrap();
        assert_eq!(recovered_again.dependencies, refused["$tuple"][2]);
    }

    #[test]
    fn recovery_entry_points_reject_malformed_dependencies_alike() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "Other", "attrs": {}});
        let dialogue = recover_dialogue(raw.clone(), 10000, Some(deps.clone()), None).unwrap_err();
        let built = input::build_recovery(&raw, 10000, Some(deps), None).unwrap_err();
        assert_eq!(dialogue, built);
        assert_eq!(
            dialogue,
            "MissingAttributeError: value of type 'Other' has no attribute 'required'"
        );
    }

    #[test]
    fn recovery_wrappers_refuse_with_null_tuples_when_budget_is_zero() {
        let raw = compaction_body(&"x".repeat(400));
        let deps = json!({"$object": "Other", "attrs": {}});
        let dialogue = recover_dialogue(raw.clone(), 0, Some(deps.clone()), None).unwrap();
        assert_eq!(dialogue, json!({"$tuple": [null, null]}));
        let built = build_recovery(raw.clone(), 0, Some(deps.clone()), None).unwrap();
        assert_eq!(built, json!({"$tuple": [null, null]}));
        let direct = input::build_recovery(&raw, 0, Some(deps.clone()), None).unwrap();
        assert_eq!(direct.dependencies, deps);
    }

    #[test]
    fn recover_dialogue_keeps_literal_dict_envelope() {
        let old = "x".repeat(400);
        let raw = format!(
            r#"{{"\ud800x":1,"model":"gpt-5","store":false,"input":[{{"type":"message","role":"system","content":"sys"}},{{"type":"message","role":"user","content":"{old}"}},{{"type":"message","role":"assistant","content":"{old} answer"}},{{"type":"message","role":"user","content":"new"}}]}}"#
        )
        .into_bytes();
        let out = recover_dialogue(raw, 100000, None, None).unwrap();
        let body = String::from_utf8(tuple_bytes(&out["$tuple"][0])).unwrap();
        assert!(body.contains("gpt-5"), "{body}");
        assert!(body.contains("new"), "{body}");
    }

    #[test]
    fn second_stage_recovery_uses_returned_dependencies() {
        let raw = br#"{"model":"m","store":false,"input":[{"type":"message","role":"user","content":"old1"},{"type":"message","role":"assistant","content":"old2"},{"type":"agent_message","author":"a","recipient":"b","content":"note"},{"type":"message","role":"user","content":"new"}]}"#.to_vec();
        let deps = json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": [2]}}});
        let first = compact_request(raw, 100000, Some(deps), None).unwrap();
        let compact = tuple_bytes(&first["$tuple"][0]);
        let remapped = first["$tuple"][2].clone();
        assert_eq!(remapped["attrs"]["required"]["$set"], json!([0]));
        let second = recover_dialogue(compact, 100000, Some(remapped), None).unwrap();
        assert_eq!(second, json!({"$tuple": [null, null]}));
    }
}
