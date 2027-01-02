//! Encoded value and JSON formatting semantics for the CLI surface.

use serde_json::{Map, Value};

use openai_responses_proxy_rust_lifecycle::lifecycle::encoded;

/// The product truthiness of an encoded value.
#[must_use]
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => match encoded::dict_view(value) {
            Some(inner) => !inner.is_empty(),
            None => !map.is_empty(),
        },
    }
}

/// The text form of an encoded value used in command output.
#[must_use]
pub fn text(value: &Value) -> String {
    encoded::value_text(value)
}

/// The dictionary view of an encoded value, if it is one.
#[must_use]
pub fn object(value: &Value) -> Option<&Map<String, Value>> {
    encoded::dict_view(value)
}

/// Look up `key`, returning JSON null when it is absent.
#[must_use]
pub fn get(map: &Map<String, Value>, key: &str) -> Value {
    map.get(key).cloned().unwrap_or(Value::Null)
}

/// Look up `key`, returning `default` when it is absent.
#[must_use]
pub fn get_default(map: &Map<String, Value>, key: &str, default: Value) -> Value {
    map.get(key).cloned().unwrap_or(default)
}

/// Whether a JSON value is an integer number.
#[must_use]
pub fn is_int(value: &Value) -> bool {
    matches!(value, Value::Number(number) if !number.is_f64())
}

fn escape_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let value = code - 0x10000;
                    let high = 0xd800 + (value >> 10);
                    let low = 0xdc00 + (value & 0x3ff);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
                }
            }
        }
    }
    out.push('"');
}

fn dump(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(text) => escape_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                dump(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.len() == 1
                && let Some(Value::Object(inner)) = map.get("$object")
            {
                dump(&Value::Object(inner.clone()), out);
                return;
            }
            out.push('{');
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                escape_string(key, out);
                out.push_str(": ");
                dump(map.get(*key).unwrap_or(&Value::Null), out);
            }
            out.push('}');
        }
    }
}

/// Canonical JSON with sorted keys and `", "` and `": "` separators.
#[must_use]
pub fn dumps(value: &Value) -> String {
    let mut out = String::new();
    dump(value, &mut out);
    out
}
