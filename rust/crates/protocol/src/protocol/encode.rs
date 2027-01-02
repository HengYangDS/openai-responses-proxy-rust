//! Value encoding for parsed JSON: markers for non-JSON values, and `$object` around a dict
//! whose keys read like a marker.

use serde_json::{Map, Number, Value, json};

use super::json::JVal;
use super::request_id::{DictRef, as_dict, string_points};

/// The keys the value encoding uses as markers; a dict that reads like one crosses under `$object`.
const MARKERS: &[&str] = &[
    "$bytes",
    "$codepoints",
    "$complex",
    "$cycle",
    "$date",
    "$datetime",
    "$decimal",
    "$dict",
    "$float",
    "$fraction",
    "$int",
    "$num",
    "$numpy",
    "$object",
    "$path",
    "$range",
    "$repr",
    "$set",
    "$time",
    "$timedelta",
    "$tuple",
    "$undefined",
    "$utf16",
    "$uuid",
];

fn marked(key: &str, inner: Value) -> Value {
    Value::Object(Map::from_iter([(key.to_string(), inner)]))
}

fn marker_shaped(o: &Map<String, Value>) -> bool {
    let names: Vec<&str> = o.keys().map(String::as_str).collect();
    marker_shaped_names(&names)
}

/// True when object keys read like a marker (`$name`), `$object` with `attrs`, or `$repr` with `text`.
pub(crate) fn marker_shaped_names(names: &[&str]) -> bool {
    match names {
        [name] => MARKERS.contains(name),
        [first, second] => {
            (*first == "$object" && *second == "attrs")
                || (*first == "$repr" && *second == "text")
                || (*second == "$object" && *first == "attrs")
                || (*second == "$repr" && *first == "text")
        }
        _ => false,
    }
}

fn encode_string(points: Vec<u32>) -> Value {
    let lo = 0xD800u32; // UTF-16 surrogate range, as in the recorder's string encoding
    let hi = 0xDFFFu32;
    if !points.iter().any(|&p| (lo..=hi).contains(&p)) {
        let text: String = points.iter().filter_map(|&p| char::from_u32(p)).collect();
        return Value::String(text);
    }
    let paired = points
        .windows(2)
        .any(|w| (lo..lo + 0x400).contains(&w[0]) && (lo + 0x400..=hi).contains(&w[1]));
    if paired {
        return json!({"$codepoints": points});
    }
    let mut units: Vec<u16> = Vec::with_capacity(points.len());
    for point in points {
        match char::from_u32(point) {
            Some(c) => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
            None => units.push(point as u16),
        }
    }
    json!({"$utf16": units})
}

/// Encode a parsed JSON value with the product markers (`$int`, `$num`, `$utf16`, `$codepoints`, `$dict`, `$object`).
pub fn encode_value(value: &JVal) -> Value {
    match value {
        JVal::Null => Value::Null,
        JVal::Bool(b) => Value::Bool(*b),
        JVal::Int(token) => match token.parse::<i64>() {
            Ok(i) => json!(i),
            Err(_) => json!({"$int": token}),
        },
        JVal::Float(x) => {
            if x.is_nan() {
                json!({"$num": "NaN"})
            } else if x.is_infinite() {
                json!({"$num": if *x > 0.0 { "Infinity" } else { "-Infinity" }})
            } else if *x == 0.0 && x.is_sign_negative() {
                json!({"$num": "-0"})
            } else {
                Number::from_f64(*x).map_or(Value::Null, Value::Number)
            }
        }
        JVal::Str(points) => encode_string(points.clone()),
        JVal::Array(items) => Value::Array(items.iter().map(encode_value).collect()),
        JVal::Object(entries) => {
            if entries
                .iter()
                .any(|(k, _)| k.iter().any(|&p| (0xD800..=0xDFFF).contains(&p)))
            {
                let pairs: Vec<Value> = entries
                    .iter()
                    .map(|(k, v)| Value::Array(vec![encode_string(k.clone()), encode_value(v)]))
                    .collect();
                return marked("$dict", Value::Array(pairs));
            }
            let map: Map<String, Value> = entries
                .iter()
                .map(|(k, v)| {
                    let key: String = k.iter().filter_map(|&p| char::from_u32(p)).collect();
                    (key, encode_value(v))
                })
                .collect();
            if marker_shaped(&map) {
                marked("$object", Value::Object(map))
            } else {
                Value::Object(map)
            }
        }
    }
}

/// Shortest round-trip digits for a float, with a decimal point or exponent.
#[must_use]
pub fn float_repr(f: f64) -> String {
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

/// The encoder reports one failure: a value it cannot encode or a non-finite number where none is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeError;

/// Encodes a value as compact JSON with optional ASCII escaping and NaN allowance; Err when
/// the value cannot be encoded.
pub fn dumps(value: &Value, ensure_ascii: bool, allow_nan: bool) -> Result<Vec<u8>, EncodeError> {
    let mut out = String::new();
    write_value(&mut out, value, ensure_ascii, allow_nan)?;
    Ok(out.into_bytes())
}

fn write_value(
    out: &mut String,
    value: &Value,
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<(), EncodeError> {
    if let Some(points) = string_points(value) {
        return write_string(out, &points, ensure_ascii);
    }
    if let Some(dict) = as_dict(value) {
        out.push('{');
        let entries: Vec<(Value, &Value)> = match &dict {
            DictRef::Map(map) => map
                .iter()
                .map(|(key, item)| (Value::String(key.clone()), item))
                .collect(),
            DictRef::Pairs(pairs) => pairs
                .iter()
                .filter_map(|pair| {
                    let [key, item] = pair.as_array()?.as_slice() else {
                        return None;
                    };
                    Some((key.clone(), item))
                })
                .collect(),
        };
        for (index, (key, item)) in entries.into_iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let Some(points) = string_points(&key) else {
                return Err(EncodeError);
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
            "NaN" | "Infinity" | "-Infinity" if !allow_nan => return Err(EncodeError),
            "NaN" | "Infinity" | "-Infinity" => out.push_str(text),
            "-0" => out.push_str("-0.0"),
            other => {
                let f: f64 = other.parse().map_err(|_| EncodeError)?;
                out.push_str(&float_repr(f));
            }
        }
        return Ok(());
    }
    if let Some(text) = marker_str(value, "$float") {
        let f: f64 = text.parse().map_err(|_| EncodeError)?;
        if !f.is_finite() && !allow_nan {
            return Err(EncodeError);
        }
        if f.is_nan() {
            out.push_str("NaN");
        } else if f.is_infinite() {
            out.push_str(if f > 0.0 { "Infinity" } else { "-Infinity" });
        } else {
            out.push_str(&float_repr(f));
        }
        return Ok(());
    }
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                let f = n.as_f64().ok_or(EncodeError)?;
                out.push_str(&float_repr(f));
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else {
                return Err(EncodeError);
            }
        }
        Value::Array(items) => write_array(out, items, ensure_ascii, allow_nan)?,
        Value::Object(_) | Value::String(_) => return Err(EncodeError),
    }
    Ok(())
}

fn write_array(
    out: &mut String,
    items: &[Value],
    ensure_ascii: bool,
    allow_nan: bool,
) -> Result<(), EncodeError> {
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

fn write_string(out: &mut String, points: &[u32], ensure_ascii: bool) -> Result<(), EncodeError> {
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
                    return Err(EncodeError);
                };
                out.push(ch);
            }
        }
    }
    out.push('"');
    Ok(())
}
