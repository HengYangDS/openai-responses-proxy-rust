//! Python `json.loads` / `json.dumps` over bridge-encoded values.

use crate::protocol::pyencode::encode_value;
use crate::protocol::pyjson::{JVal, decode_json_bytes, parse_json};
use serde_json::{Map, Value, json};

fn parse(raw: &[u8]) -> Option<JVal> {
    let chars = decode_json_bytes(raw).ok()?;
    parse_json(&chars).ok()
}

/// `json.loads(raw)`; None where Python raises TypeError, ValueError, RecursionError or
/// UnicodeError.
pub fn loads(raw: &[u8]) -> Option<Value> {
    parse(raw).map(|parsed| encode_value(&parsed))
}

/// `json.loads(raw, parse_float=_finite, parse_constant=_finite)`: None when any number is not
/// finite or the bytes are not valid JSON.
pub fn loads_finite(raw: &[u8]) -> Option<Value> {
    parse(raw)
        .filter(|parsed| !has_non_finite(parsed))
        .map(|parsed| encode_value(&parsed))
}

fn has_non_finite(value: &JVal) -> bool {
    match value {
        JVal::Float(f) => !f.is_finite(),
        JVal::Array(items) => items.iter().any(has_non_finite),
        JVal::Object(entries) => entries.iter().any(|(_, v)| has_non_finite(v)),
        _ => false,
    }
}

/// `json.dumps(value, ensure_ascii=..., separators=(",", ":"), allow_nan=...)` followed by
/// `.encode()`; Err where Python raises TypeError, ValueError or UnicodeEncodeError.
pub fn dumps(
    value: &Value,
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<Vec<u8>, crate::protocol::pyencode::EncodeError> {
    crate::protocol::pyencode::dumps(value, ensure_ascii, allow_nan)
}

/// Python's `repr(float)`: shortest round-trip digits, with a decimal point or exponent.
pub fn py_float_repr(f: f64) -> String {
    crate::protocol::pyencode::py_float_repr(f)
}

/// A Python `bytes` as the bridge writes it.
pub fn bytes_value(data: &[u8]) -> Value {
    json!({"$bytes": data})
}

/// A Python dict as the bridge writes it (marker-shaped maps cross under `$object`).
pub fn dict_value(map: Map<String, Value>) -> Value {
    crate::replay::pyval::py_dict(map)
}
