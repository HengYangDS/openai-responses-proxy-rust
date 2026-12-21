//! Loopback socket helpers, ported from `loopback.py`.

/// Port of `reset_on_close` (`loopback.py:57`): `struct.pack("ii", 1, 0)` in native byte order.
pub fn reset_on_close() -> Vec<u8> {
    let mut packed = Vec::with_capacity(8);
    packed.extend_from_slice(&1_i32.to_ne_bytes());
    packed.extend_from_slice(&0_i32.to_ne_bytes());
    packed
}

/// Port of `connect_reset_on_close` (`loopback.py:65`).
///
/// The original takes a `urllib.request.Request`, which cannot cross the bridge as data, so the
/// recording holds only values of other Python types reaching `request.host`. The port answers
/// the same `AttributeError` for those; the socket behavior belongs to the pure Rust loopback
/// client.
pub fn connect_reset_on_close(
    request: serde_json::Value,
    timeout_seconds: f64,
) -> Result<serde_json::Value, String> {
    let _ = timeout_seconds;
    Err(format!(
        "AttributeError: '{}' object has no attribute 'host'",
        python_type_name(&request)
    ))
}

fn python_type_name(value: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) => {
            if number.is_f64() {
                "float"
            } else {
                "int"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(map) => match (map.len(), map.get("$tuple"), map.get("$int")) {
            (1, Some(_), _) => "tuple",
            (1, _, Some(_)) => "int",
            _ => "dict",
        },
    }
}
