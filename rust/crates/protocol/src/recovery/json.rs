//! JSON decoding and encoding over encoded values.

use crate::protocol::encode::encode_value;
use crate::protocol::json::{
    JVal, MAX_EXPANDED_REQUEST_BYTES, decode_json_bytes, estimated_value_bytes, parse_json,
};
use serde_json::{Map, Value, json};

fn parse(raw: &[u8]) -> Option<JVal> {
    let chars = decode_json_bytes(raw)?;
    let parsed = parse_json(&chars)?;
    (estimated_value_bytes(&parsed) <= MAX_EXPANDED_REQUEST_BYTES).then_some(parsed)
}

/// Decodes JSON bytes into an encoded value; None on any decoding failure.
pub(crate) fn loads(raw: &[u8]) -> Option<Value> {
    parse(raw).map(|parsed| encode_value(&parsed))
}

/// Decode JSON bytes; `None` when the bytes are invalid or any number is not finite.
pub(crate) fn loads_finite(raw: &[u8]) -> Option<Value> {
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

/// Encodes an encoded value as compact JSON bytes with optional ASCII escaping and NaN
/// allowance; Err when the value cannot be encoded.
pub(crate) fn dumps(
    value: &Value,
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<Vec<u8>, crate::protocol::encode::EncodeError> {
    crate::protocol::encode::dumps(value, ensure_ascii, allow_nan)
}

/// Shortest round-trip digits for a float, with a decimal point or exponent.
pub(crate) fn float_repr(f: f64) -> String {
    crate::protocol::encode::float_repr(f)
}

/// A byte string encoded as the `$bytes` marker.
pub(crate) fn bytes_value(data: &[u8]) -> Value {
    json!({"$bytes": data})
}

/// A dict in encoded form (marker-shaped maps cross under `$object`).
pub(crate) fn dict_value(map: Map<String, Value>) -> Value {
    crate::replay::values::dict_from_map(map)
}
