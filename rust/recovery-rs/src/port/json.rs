//! Python `json.loads` / `json.dumps` over bridge-encoded values.

use protocol_rs::port::pyencode::encode_value;
use protocol_rs::port::pyjson::{JVal, decode_json_bytes, parse_json};
use replay_rs::port::pyval::{as_dict, py_str_points};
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
pub fn dumps(value: &Value, ensure_ascii: bool, allow_nan: bool) -> Result<Vec<u8>, ()> {
    let mut out = String::new();
    write_value(&mut out, value, ensure_ascii, allow_nan)?;
    Ok(out.into_bytes())
}

fn write_value(
    out: &mut String,
    value: &Value,
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<(), ()> {
    if let Some(points) = py_str_points(value) {
        return write_string(out, &points, ensure_ascii);
    }
    if let Some(dict) = as_dict(value) {
        out.push('{');
        for (index, (key, item)) in dict.entries().into_iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let Some(points) = py_str_points(&key) else {
                return Err(());
            };
            write_string(out, &points, ensure_ascii)?;
            out.push(':');
            write_value(out, item, ensure_ascii, allow_nan)?;
        }
        out.push('}');
        return Ok(());
    }
    if let Some(items) = single(value, "$tuple").and_then(Value::as_array) {
        write_array(out, items, ensure_ascii, allow_nan)?;
        return Ok(());
    }
    if let Some(token) = marker_str(value, "$int") {
        out.push_str(token);
        return Ok(());
    }
    if let Some(text) = marker_str(value, "$num") {
        match text {
            "NaN" | "Infinity" | "-Infinity" if !allow_nan => return Err(()),
            "NaN" | "Infinity" | "-Infinity" => out.push_str(text),
            "-0" => out.push_str("-0.0"),
            other => {
                let f: f64 = other.parse().map_err(|_| ())?;
                out.push_str(&py_float_repr(f));
            }
        }
        return Ok(());
    }
    if let Some(text) = marker_str(value, "$float") {
        let f: f64 = text.parse().map_err(|_| ())?;
        if !f.is_finite() && !allow_nan {
            return Err(());
        }
        if f.is_nan() {
            out.push_str("NaN");
        } else if f.is_infinite() {
            out.push_str(if f > 0.0 { "Infinity" } else { "-Infinity" });
        } else {
            out.push_str(&py_float_repr(f));
        }
        return Ok(());
    }
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                let f = n.as_f64().ok_or(())?;
                out.push_str(&py_float_repr(f));
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else {
                return Err(());
            }
        }
        Value::Array(items) => write_array(out, items, ensure_ascii, allow_nan)?,
        Value::Object(_) | Value::String(_) => return Err(()),
    }
    Ok(())
}

fn write_array(
    out: &mut String,
    items: &[Value],
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<(), ()> {
    out.push('[');
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_value(out, item, ensure_ascii, allow_nan)?;
    }
    out.push(']');
    Ok(())
}

fn single<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.len() != 1 {
        return None;
    }
    o.get(key)
}

fn marker_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    single(value, key)?.as_str()
}

fn write_string(out: &mut String, points: &[u32], ensure_ascii: bool) -> Result<(), ()> {
    out.push('"');
    for &c in points {
        match c {
            0x22 => out.push_str("\\\""),
            0x5c => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            0x0a => out.push_str("\\n"),
            0x0d => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            c if c < 0x20 => out.push_str(&format!("\\u{c:04x}")),
            c if ensure_ascii && c >= 0x7f => {
                if c > 0xffff {
                    let v = c - 0x10000;
                    out.push_str(&format!(
                        "\\u{:04x}\\u{:04x}",
                        0xD800 + (v >> 10),
                        0xDC00 + (v & 0x3FF)
                    ));
                } else {
                    out.push_str(&format!("\\u{c:04x}"));
                }
            }
            c => {
                let Some(ch) = char::from_u32(c) else {
                    return Err(());
                };
                out.push(ch);
            }
        }
    }
    out.push('"');
    Ok(())
}

/// Python's `repr(float)` (shortest round-trip digits, fixed in `[-4, 16)`, else scientific).
pub fn py_float_repr(f: f64) -> String {
    if f == 0.0 {
        return (if f.is_sign_negative() { "-0.0" } else { "0.0" }).to_string();
    }
    let neg = f < 0.0;
    let sci = format!("{:e}", f.abs());
    let Some((mant, exp_text)) = sci.split_once('e') else {
        return sci;
    };
    let Ok(exp) = exp_text.parse::<i32>() else {
        return sci;
    };
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if (-4..16).contains(&exp) {
        if exp >= 0 {
            let int_len = (exp + 1) as usize;
            if digits.len() <= int_len {
                out.push_str(digits);
                for _ in digits.len()..int_len {
                    out.push('0');
                }
                out.push_str(".0");
            } else {
                out.push_str(&digits[..int_len]);
                out.push('.');
                out.push_str(&digits[int_len..]);
            }
        } else {
            out.push_str("0.");
            for _ in 0..(-exp - 1) {
                out.push('0');
            }
            out.push_str(digits);
        }
    } else {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp >= 0 { '+' } else { '-' });
        let abs = exp.abs();
        if abs < 10 {
            out.push('0');
        }
        out.push_str(&abs.to_string());
    }
    out
}

/// A Python `bytes` as the bridge writes it.
pub fn bytes_value(data: &[u8]) -> Value {
    json!({"$bytes": data})
}

/// A Python dict as the bridge writes it (marker-shaped maps cross under `$object`).
pub fn dict_value(map: Map<String, Value>) -> Value {
    replay_rs::port::pyval::py_dict(map)
}
