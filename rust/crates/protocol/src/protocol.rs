//! The Rust port of `src/openai_responses_proxy/protocol/`.
//!
//! `sse_event_data` and `validate_json_response` read JSON the way Python's `json.loads` reads
//! bytes: the same encodings, constants, duplicate keys, integer limits and string escapes.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use serde_json::{Value, json};

pub mod pyencode;
pub mod pyjson;
mod pyval;

use pyencode::encode_value;
use pyjson::{JVal, decode_json_bytes, parse_json};
use pyval::{as_dict, find_request_id, py_str_points};

const INVALID_EVENT: &str = "openai_responses_proxy_rust.protocol.response.ResponseValidationError: invalid_responses_event";
const INVALID_BODY: &str = "ValueError: invalid_responses_success_body";

/// Port of `validation_reason` (`src/openai_responses_proxy/protocol/response.py:35`).
pub fn validation_reason(error: Value) -> Result<String, String> {
    if let Value::Object(map) = &error
        && map.len() == 2
        && matches!(map.get("$object"), Some(Value::String(n)) if n == "ResponseValidationError")
        && let Some(Value::Object(attrs)) = map.get("attrs")
        && let Some(Value::String(reason)) = attrs.get("reason")
    {
        return Ok(reason.clone());
    }
    Ok("unknown".to_string())
}

/// Port of `error_payload` (`src/openai_responses_proxy/protocol/response.py:40`).
///
/// `reason` defaults to `None` in the source.
///
/// `attempts` defaults to `None` in the source.
pub fn error_payload(
    message: String,
    error_type: String,
    code: String,
    reason: Option<String>,
    attempts: Option<i64>,
) -> Result<Vec<u8>, String> {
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

/// `json.dumps(..., ensure_ascii=True)` for one string.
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

/// Port of `sse_event_data` (`src/openai_responses_proxy/protocol/response.py:57`).
pub fn sse_event_data(raw_event: Vec<u8>) -> Result<Value, String> {
    let mut fields: Vec<&[u8]> = Vec::new();
    for line in splitlines(&raw_event) {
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
    let chars = decode_json_bytes(&data).map_err(|_| INVALID_EVENT.to_string())?;
    let parsed = parse_json(&chars).map_err(|_| INVALID_EVENT.to_string())?;
    Ok(encode_value(&parsed))
}

/// `bytes.splitlines()`: `\n`, `\r` and `\r\n` only.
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

/// Port of `failure_diagnostic` (`src/openai_responses_proxy/protocol/response.py:73`).
pub fn failure_diagnostic(error: Value) -> Result<Value, String> {
    let Some(dict) = as_dict(&error) else {
        return Ok(json!({"$tuple": ["unknown", "none"]}));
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
        .and_then(py_str_points)
        .and_then(|mut points| {
            points.truncate(2048);
            find_request_id(&points)
        })
        .unwrap_or_else(|| "none".to_string());
    Ok(json!({"$tuple": [code, request_id]}))
}

fn token_matches(points: &[u32], extra: u32) -> bool {
    (1..=64).contains(&points.len())
        && points
            .iter()
            .all(|&c| matches!(c, 0x61..=0x7a | 0x30..=0x39 | 0x5f) || c == extra)
}

/// Port of `stream_error_code` (`src/openai_responses_proxy/protocol/response.py:92`).
pub fn stream_error_code(event: Value) -> Result<String, String> {
    let Some(dict) = as_dict(&event) else {
        return Ok("unknown".to_string());
    };
    let mut code = dict.get("code").filter(|v| !v.is_null());
    if code.is_none()
        && let Some(nested) = dict.get("error").and_then(as_dict)
    {
        code = nested.get("code");
    }
    let Some(points) = code.and_then(py_str_points) else {
        return Ok("unknown".to_string());
    };
    if !token_matches(&points, 0) {
        return Ok("unknown".to_string());
    }
    Ok(points.iter().filter_map(|&c| char::from_u32(c)).collect())
}

/// Port of `event_type_label` (`src/openai_responses_proxy/protocol/response.py:108`).
pub fn event_type_label(event_type: Value) -> Result<String, String> {
    let Some(points) = py_str_points(&event_type) else {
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

/// Port of `validate_json_response` (`src/openai_responses_proxy/protocol/response.py:115`).
pub fn validate_json_response(raw_response: Vec<u8>) -> Result<Value, String> {
    let chars = decode_json_bytes(&raw_response).map_err(|_| INVALID_BODY.to_string())?;
    let payload = parse_json(&chars).map_err(|_| INVALID_BODY.to_string())?;
    let JVal::Object(entries) = &payload else {
        return Err("TypeError: invalid_responses_success_body".to_string());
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
        _ => return Err(INVALID_BODY.to_string()),
    };
    Ok(json!({"$tuple": [{"$bytes": raw_response}, status]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_payload_escapes_like_python() {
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
    fn sse_event_data_reads_python_json() {
        let call = |raw: &[u8]| sse_event_data(raw.to_vec());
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
            "TypeError: invalid_responses_success_body"
        );
        assert_eq!(
            validate_json_response(b"{\"status\": 1}".to_vec()).unwrap_err(),
            INVALID_BODY
        );
        assert_eq!(
            validate_json_response(b"{\"status\": \"in_progress\"}".to_vec()).unwrap_err(),
            INVALID_BODY
        );
        assert_eq!(
            validate_json_response(b"".to_vec()).unwrap_err(),
            INVALID_BODY
        );
    }

    #[test]
    fn failure_diagnostic_finds_request_id() {
        let diag = |error: Value| failure_diagnostic(error).unwrap();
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
            stream_error_code(json!({"code": "rate_limit_exceeded"})).unwrap(),
            "rate_limit_exceeded"
        );
        assert_eq!(
            stream_error_code(json!({"code": null, "error": {"code": "server_error"}})).unwrap(),
            "server_error"
        );
        assert_eq!(
            stream_error_code(json!({"code": "", "error": {"code": "x"}})).unwrap(),
            "unknown"
        );
        assert_eq!(
            stream_error_code(json!({"code": 5, "error": {"code": "x"}})).unwrap(),
            "unknown"
        );
        assert_eq!(
            stream_error_code(json!({"$object": {"code": "server_error"}})).unwrap(),
            "server_error"
        );
        assert_eq!(
            event_type_label(json!("response.output_text.delta")).unwrap(),
            "response.output_text.delta"
        );
        assert_eq!(event_type_label(json!("")).unwrap(), "untyped");
        assert_eq!(event_type_label(json!(123)).unwrap(), "untyped");
        assert_eq!(event_type_label(json!("Bad")).unwrap(), "other");
        assert_eq!(event_type_label(json!("a".repeat(65))).unwrap(), "other");
    }

    #[test]
    fn validation_reason_reads_only_the_owned_class() {
        assert_eq!(validation_reason(json!({"$object": "ResponseValidationError", "attrs": {"reason": "invalid_responses_event"}})).unwrap(), "invalid_responses_event");
        assert_eq!(
            validation_reason(json!({"reason": "invalid_responses_event"})).unwrap(),
            "unknown"
        );
        assert_eq!(validation_reason(json!(null)).unwrap(), "unknown");
    }
}
