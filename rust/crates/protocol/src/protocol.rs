//! Protocol encoding and validation for the Responses wire contract.
//!
//! `sse_event_data` and `validate_json_response` read JSON bytes with the same encodings,
//! constants, duplicate keys, integer limits and string escapes as the product's JSON decoder.

use std::fmt::Write as _;

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Value, json};

pub mod encode;
pub mod json;
mod request_id;

use encode::encode_value;
use json::{JVal, parse_json_bytes};
use request_id::{as_dict, find_request_id, string_points};

fn invalid_event() -> errors::ProductError {
    errors::labelled(errors::RESPONSE_VALIDATION, "invalid_responses_event")
}

fn invalid_body() -> errors::ProductError {
    errors::labelled(errors::INVALID_VALUE, "invalid_responses_success_body")
}

/// The validation reason carried by a `ResponseValidationError`, or `"unknown"` for any other error.
pub fn validation_reason(error: Value) -> errors::Result<String> {
    if let Value::Object(map) = &error
        && map.len() == 2
        && matches!(map.get("$object"), Some(Value::String(n)) if n == errors::RESPONSE_VALIDATION.as_str())
        && let Some(Value::Object(attrs)) = map.get("attrs")
        && let Some(Value::String(reason)) = attrs.get("reason")
    {
        return Ok(reason.clone());
    }
    Ok("unknown".to_string())
}

/// Build the encoded error payload; `reason` and `attempts` are omitted when `None`.
pub fn error_payload(
    message: String,
    error_type: String,
    code: String,
    reason: Option<String>,
    attempts: Option<i64>,
) -> errors::Result<Vec<u8>> {
    let mut out = String::from("{\"error\":{\"message\":");
    push_json_str(&mut out, &message);
    out.push_str(",\"type\":");
    push_json_str(&mut out, &error_type);
    out.push_str(",\"code\":");
    push_json_str(&mut out, &code);
    if let Some(reason) = &reason {
        out.push_str(",\"reason\":");
        push_json_str(&mut out, reason);
    }
    if let Some(attempts) = attempts {
        let _ = write!(out, ",\"attempts\":{attempts}");
    }
    out.push_str("}}");
    Ok(out.into_bytes())
}

/// Build the payload sent when bounded Responses recovery is exhausted.
pub fn recovery_exhausted_payload(attempts: i64) -> errors::Result<Vec<u8>> {
    error_payload(
        "Upstream rejected bounded Responses recovery; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "response_failed_recovery_exhausted".to_string(),
        None,
        Some(attempts),
    )
}

/// Build the payload sent when a stream ends before content after bounded reconnects.
pub fn stream_pre_content_exhausted_payload(attempts: i64) -> errors::Result<Vec<u8>> {
    error_payload(
        "Upstream stream ended before content after bounded reconnects; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "stream_pre_content_exhausted".to_string(),
        None,
        Some(attempts),
    )
}

/// Append a JSON string literal, escaping quotes, backslashes and control characters; non-ASCII characters are written as UTF-16 `\uXXXX` escapes.
fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) >= 0x7f => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Decode the data fields of one SSE event into an encoded value; empty or `[DONE]` data yields null.
pub fn sse_event_data(raw_event: &[u8]) -> errors::Result<Value> {
    let mut fields: Vec<&[u8]> = Vec::new();
    for line in splitlines(raw_event) {
        let (name, value) = match line.iter().position(|&b| b == b':') {
            Some(at) => (&line[..at], &line[at + 1..]),
            None => (line, &line[line.len()..]),
        };
        if name == b"data" {
            fields.push(value.strip_prefix(b" ").unwrap_or(value));
        }
    }
    let data = fields.join(&b"\n"[..]);
    if data.is_empty() || data == b"[DONE]" {
        return Ok(Value::Null);
    }
    let parsed = parse_json_bytes(&data).ok_or_else(invalid_event)?;
    Ok(encode_value(&parsed))
}

/// Split on `\n`, `\r` and `\r\n` line endings only.
fn splitlines(bytes: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                lines.push(&bytes[start..i]);
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            b'\n' => {
                lines.push(&bytes[start..i]);
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        lines.push(&bytes[start..]);
    }
    lines
}

/// Extract the failure code and request id from an upstream error object as a `$tuple`.
pub fn failure_diagnostic(error: &Value) -> errors::Result<Value> {
    let Some(dict) = as_dict(error) else {
        return Ok(
            openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![
                json!("unknown"),
                json!("none"),
            ]),
        );
    };
    let code = match dict.get("code") {
        Some(Value::String(s))
            if matches!(
                s.as_str(),
                "server_error" | "rate_limit_exceeded" | "invalid_prompt"
            ) =>
        {
            s.clone()
        }
        _ => "unknown".to_string(),
    };
    let request_id = dict
        .get("message")
        .and_then(string_points)
        .and_then(|mut points| {
            points.truncate(2048);
            find_request_id(&points)
        })
        .unwrap_or_else(|| "none".to_string());
    Ok(
        openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![
            json!(code),
            json!(request_id),
        ]),
    )
}

fn token_matches(points: &[u32], extra: u32) -> bool {
    (1..=64).contains(&points.len())
        && points
            .iter()
            .all(|&c| matches!(c, 0x61..=0x7a | 0x30..=0x39 | 0x5f) || c == extra)
}

/// The token-shaped error code of a stream error event, or `"unknown"`.
pub fn stream_error_code(event: &Value) -> errors::Result<String> {
    let Some(dict) = as_dict(event) else {
        return Ok("unknown".to_string());
    };
    let mut code = dict.get("code").filter(|v| !v.is_null());
    if code.is_none()
        && let Some(nested) = dict.get("error").and_then(as_dict)
    {
        code = nested.get("code");
    }
    let Some(points) = code.and_then(string_points) else {
        return Ok("unknown".to_string());
    };
    if !token_matches(&points, 0) {
        return Ok("unknown".to_string());
    }
    Ok(points.iter().filter_map(|&c| char::from_u32(c)).collect())
}

/// The event type label for diagnostics, or `"untyped"` when absent and `"other"` when not token-shaped.
pub fn event_type_label(event_type: &Value) -> errors::Result<String> {
    let Some(points) = string_points(event_type) else {
        return Ok("untyped".to_string());
    };
    if points.is_empty() {
        return Ok("untyped".to_string());
    }
    if token_matches(&points, 0x2e) {
        Ok(points.iter().filter_map(|&c| char::from_u32(c)).collect())
    } else {
        Ok("other".to_string())
    }
}

/// Validate a successful non-streaming response body and encode its payload.
pub fn validate_json_response(raw_response: Vec<u8>) -> errors::Result<Value> {
    let payload = parse_json_bytes(&raw_response).ok_or_else(invalid_body)?;
    let JVal::Object(entries) = &payload else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            "invalid_responses_success_body",
        ));
    };
    let key: Vec<u32> = "status".chars().map(u32::from).collect();
    let status = match entries.iter().find(|(k, _)| *k == key).map(|(_, v)| v) {
        Some(JVal::Str(points))
            if points == &"completed".chars().map(u32::from).collect::<Vec<_>>()
                || points == &"incomplete".chars().map(u32::from).collect::<Vec<_>>() =>
        {
            points
                .iter()
                .filter_map(|&c| char::from_u32(c))
                .collect::<String>()
        }
        _ => return Err(invalid_body()),
    };
    let bytes = openai_responses_proxy_rust_runtime::json_value::bytes_value(&raw_response);
    Ok(openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![bytes, json!(status)]))
}

#[cfg(test)]
mod properties;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_payload_escapes_json() {
        let out = error_payload(
            "a\"b\\c\x7fé\u{1f600}".into(),
            "t".into(),
            "c".into(),
            Some("r".into()),
            Some(3),
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            r#"{"error":{"message":"a\"b\\c\u007f\u00e9\ud83d\ude00","type":"t","code":"c","reason":"r","attempts":3}}"#
        );
    }

    #[test]
    fn exhausted_payloads_are_terminal_errors() {
        let recovery = recovery_exhausted_payload(3).unwrap();
        assert_eq!(
            String::from_utf8(recovery).unwrap(),
            r#"{"error":{"message":"Upstream rejected bounded Responses recovery; retry the turn","type":"upstream_unavailable","code":"response_failed_recovery_exhausted","attempts":3}}"#
        );
        let stream = stream_pre_content_exhausted_payload(2).unwrap();
        assert_eq!(
            String::from_utf8(stream).unwrap(),
            r#"{"error":{"message":"Upstream stream ended before content after bounded reconnects; retry the turn","type":"upstream_unavailable","code":"stream_pre_content_exhausted","attempts":2}}"#
        );
    }

    #[test]
    fn sse_event_data_reads_json() {
        let call = |raw: &[u8]| sse_event_data(raw);
        assert_eq!(
            call(b"data: {\"a\": NaN}").unwrap(),
            json!({"a": {"$num": "NaN"}})
        );
        assert_eq!(
            call(b"data: {\"$num\": \"NaN\"}").unwrap(),
            json!({"$object": {"$num": "NaN"}})
        );
        assert_eq!(call(b"data: 1e999").unwrap(), json!({"$num": "Infinity"}));
        assert_eq!(call(b"data: -0.0").unwrap(), json!({"$num": "-0"}));
        assert_eq!(
            call(b"data: 123456789012345678901234567890").unwrap(),
            json!({"$int": "123456789012345678901234567890"})
        );
        assert_eq!(
            call(b"data: \"\\ud800\"").unwrap(),
            json!({"$utf16": [0xD800]})
        );
        assert_eq!(call(b"data: \"\\ud83d\\ude00\"").unwrap(), json!("😀"));
        assert_eq!(
            call(b"data: {\"a\": 1, \"b\": 2, \"a\": 3}")
                .unwrap()
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(call(b"data: \"x\"\r").unwrap(), json!("x"));
        assert_eq!(call(b"data: [DONE]").unwrap(), Value::Null);
        assert!(call(b"data: not json").is_err());
        assert!(call(b"data: \xff\xfe").is_err());
        assert_eq!(
            call(b"data: \xef\xbb\xbf{\"a\":1}").unwrap(),
            json!({"a": 1})
        );
        assert_eq!(call(b"data: \xfe\xff\x001").unwrap(), json!(1));
    }

    #[test]
    fn validate_json_response_checks_terminal_status() {
        let ok = validate_json_response(br#"{"status":"completed"}"#.to_vec()).unwrap();
        assert_eq!(
            ok,
            json!({"$tuple": [{"$bytes": br#"{"status":"completed"}"#.to_vec()}, "completed"]})
        );
        assert_eq!(
            validate_json_response(b"[]".to_vec()).unwrap_err(),
            "InvalidTypeError: invalid_responses_success_body"
        );
        assert_eq!(
            validate_json_response(b"{\"status\": 1}".to_vec()).unwrap_err(),
            invalid_body()
        );
        assert_eq!(
            validate_json_response(b"{\"status\": \"in_progress\"}".to_vec()).unwrap_err(),
            invalid_body()
        );
        assert_eq!(
            validate_json_response(b"".to_vec()).unwrap_err(),
            invalid_body()
        );
    }

    #[test]
    fn failure_diagnostic_finds_request_id() {
        let diag = |error: Value| failure_diagnostic(&error).unwrap();
        let uid = "12345678-1234-1234-1234-123456789abc";
        assert_eq!(
            diag(
                json!({"code": "server_error", "message": format!("Request ID: {}", uid.to_uppercase())})
            ),
            json!({"$tuple": ["server_error", uid]})
        );
        assert_eq!(
            diag(json!({"code": "other", "message": format!("request_id:{}", uid)})),
            json!({"$tuple": ["unknown", uid]})
        );
        assert_eq!(
            diag(json!({"code": "server_error", "message": format!("xrequest_id:{}", uid)})),
            json!({"$tuple": ["server_error", "none"]})
        );
        assert_eq!(
            diag(json!({"code": "server_error", "message": format!("request_id:{}x", uid)})),
            json!({"$tuple": ["server_error", "none"]})
        );
        assert_eq!(
            diag(json!({"code": "server_error", "message": format!("request_id:{}.", uid)})),
            json!({"$tuple": ["server_error", uid]})
        );
        assert_eq!(
            diag(json!({"message": "request_id:".to_string() + &"x".repeat(2050) + uid})),
            json!({"$tuple": ["unknown", "none"]})
        );
        assert_eq!(diag(json!("x")), json!({"$tuple": ["unknown", "none"]}));
    }

    #[test]
    fn stream_error_code_and_event_type_label() {
        assert_eq!(
            stream_error_code(&json!({"code": "rate_limit_exceeded"})).unwrap(),
            "rate_limit_exceeded"
        );
        assert_eq!(
            stream_error_code(&json!({"code": null, "error": {"code": "server_error"}})).unwrap(),
            "server_error"
        );
        assert_eq!(
            stream_error_code(&json!({"code": "", "error": {"code": "x"}})).unwrap(),
            "unknown"
        );
        assert_eq!(
            stream_error_code(&json!({"code": 5, "error": {"code": "x"}})).unwrap(),
            "unknown"
        );
        assert_eq!(
            stream_error_code(&json!({"$object": {"code": "server_error"}})).unwrap(),
            "server_error"
        );
        assert_eq!(
            event_type_label(&json!("response.output_text.delta")).unwrap(),
            "response.output_text.delta"
        );
        assert_eq!(event_type_label(&json!("")).unwrap(), "untyped");
        assert_eq!(event_type_label(&json!(123)).unwrap(), "untyped");
        assert_eq!(event_type_label(&json!("Bad")).unwrap(), "other");
        assert_eq!(event_type_label(&json!("a".repeat(65))).unwrap(), "other");
    }

    #[test]
    fn validation_reason_reads_only_the_owned_class() {
        assert_eq!(validation_reason(json!({"$object": errors::RESPONSE_VALIDATION.as_str(), "attrs": {"reason": "invalid_responses_event"}})).unwrap(), "invalid_responses_event");
        assert_eq!(
            validation_reason(json!({"reason": "invalid_responses_event"})).unwrap(),
            "unknown"
        );
        assert_eq!(validation_reason(json!(null)).unwrap(), "unknown");
    }
}
