//! Equality and compact JSON for encoded values.

use serde_json::Value;

use super::{DictRef, as_dict, string_points};

#[derive(Clone)]
enum Int {
    Small(i128),
    Big(bool, String),
}

enum Num {
    Int(Int),
    Float(f64),
}

fn int_from_digits(text: &str) -> Int {
    if let Ok(v) = text.parse::<i128>() {
        return Int::Small(v);
    }
    let (neg, rest) = match text.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits = rest.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    Int::Big(neg && digits != "0", digits.to_string())
}

fn int_parts(int: &Int) -> (bool, String) {
    match int {
        Int::Small(v) => (*v < 0, v.unsigned_abs().to_string()),
        Int::Big(neg, digits) => (*neg, digits.clone()),
    }
}

fn num_marker(text: &str) -> Option<f64> {
    Some(match text {
        "NaN" => f64::NAN,
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "-0" => -0.0,
        other => other.parse::<f64>().ok()?,
    })
}

fn numeric(value: &Value) -> Option<Num> {
    match value {
        Value::Bool(b) => Some(Num::Int(Int::Small(i128::from(*b)))),
        Value::Number(n) => {
            if n.is_f64() {
                Some(Num::Float(n.as_f64()?))
            } else if let Some(i) = n.as_i64() {
                Some(Num::Int(Int::Small(i128::from(i))))
            } else {
                Some(Num::Int(Int::Small(i128::from(n.as_u64()?))))
            }
        }
        Value::Object(o) if o.len() == 1 => {
            let (key, inner) = o.iter().next()?;
            match key.as_str() {
                "$int" => inner.as_str().map(int_from_digits).map(Num::Int),
                "$num" => inner.as_str().and_then(num_marker).map(Num::Float),
                "$float" => inner
                    .as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(Num::Float),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Exact `int == float` comparison: the double's mathematical value, not its rounding.
fn int_eq_float(int: &Int, f: f64) -> bool {
    if !f.is_finite() || f.fract() != 0.0 {
        return false;
    }
    let (neg_f, abs_f) = (f.is_sign_negative(), f.abs());
    let (neg_i, digits_i) = int_parts(int);
    if abs_f == 0.0 {
        return digits_i == "0";
    }
    let bits = abs_f.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    let frac = bits & ((1u64 << 52) - 1);
    let mut m = (1u64 << 52) | frac;
    let mut e = exp - 52;
    while e < 0 {
        if !m.is_multiple_of(2) {
            return false;
        }
        m /= 2;
        e += 1;
    }
    let mut digits: Vec<u8> = m.to_string().bytes().map(|b| b - b'0').collect();
    for _ in 0..e {
        let mut carry = 0u8;
        for d in digits.iter_mut().rev() {
            let x = *d * 2 + carry;
            *d = x % 10;
            carry = x / 10;
        }
        if carry > 0 {
            digits.insert(0, carry);
        }
    }
    let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
    let text = text.trim_start_matches('0');
    let text = if text.is_empty() { "0" } else { text };
    neg_f == neg_i && text == digits_i
}

fn marker_array<'a>(value: &'a Value, key: &str) -> Option<&'a [Value]> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.len() != 1 {
        return None;
    }
    let (k, inner) = o.iter().next()?;
    if k != key {
        return None;
    }
    inner.as_array().map(Vec::as_slice)
}

fn instance(value: &Value) -> Option<(&str, &Value)> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.len() != 2 {
        return None;
    }
    let Value::String(name) = o.get("$object")? else {
        return None;
    };
    Some((name.as_str(), o.get("attrs")?))
}

/// Whether two dict views have the same entry count and every entry of the first matches the first same-key entry of the second with an equal value.
#[must_use]
pub fn dict_eq(a: &DictRef<'_>, b: &DictRef<'_>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let b_entries = b.entries();
    for (ka, va) in a.entries() {
        let Some((_, vb)) = b_entries.iter().find(|(kb, _)| value_eq(&ka, kb)) else {
            return false;
        };
        if !value_eq(va, vb) {
            return false;
        }
    }
    true
}

/// Equality over encoded values.
#[must_use]
pub fn value_eq(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (numeric(a), numeric(b)) {
        return match (x, y) {
            (Num::Int(i), Num::Int(j)) => int_parts(&i) == int_parts(&j),
            (Num::Float(f), Num::Float(g)) => f == g || (f.is_nan() && g.is_nan()),
            (Num::Int(i), Num::Float(f)) | (Num::Float(f), Num::Int(i)) => int_eq_float(&i, f),
        };
    }
    if let (Some(x), Some(y)) = (string_points(a), string_points(b)) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (marker_array(a, "$tuple"), marker_array(b, "$tuple")) {
        return x.len() == y.len() && x.iter().zip(y).all(|(p, q)| value_eq(p, q));
    }
    if marker_array(a, "$tuple").is_some() || marker_array(b, "$tuple").is_some() {
        return false;
    }
    if let (Some(x), Some(y)) = (marker_array(a, "$set"), marker_array(b, "$set")) {
        return x.len() == y.len() && x.iter().all(|p| y.iter().any(|q| value_eq(p, q)));
    }
    if marker_array(a, "$set").is_some() || marker_array(b, "$set").is_some() {
        return false;
    }
    if let (Some(x), Some(y)) = (marker_array(a, "$bytes"), marker_array(b, "$bytes")) {
        return x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.as_u64() == q.as_u64());
    }
    if marker_array(a, "$bytes").is_some() || marker_array(b, "$bytes").is_some() {
        return false;
    }
    if let (Some(x), Some(y)) = (as_dict(a), as_dict(b)) {
        return dict_eq(&x, &y);
    }
    if as_dict(a).is_some() || as_dict(b).is_some() {
        return false;
    }
    if let (Some((na, aa)), Some((nb, ab))) = (instance(a), instance(b)) {
        return na == nb && value_eq(aa, ab);
    }
    if instance(a).is_some() || instance(b).is_some() {
        return false;
    }
    a == b
}

/// Serialize a JSON value compactly without ASCII escaping, as code points.
#[must_use]
pub fn json_dumps_compact(value: &Value) -> Vec<u32> {
    let mut out = Vec::new();
    write_json(&mut out, value);
    out
}

fn write_json(out: &mut Vec<u32>, value: &Value) {
    if let Some(points) = string_points(value) {
        out.push(u32::from('"'));
        for c in points {
            match c {
                0x22 => out.extend("\\\"".chars().map(u32::from)),
                0x5c => out.extend("\\\\".chars().map(u32::from)),
                0x08 => out.extend("\\b".chars().map(u32::from)),
                0x0c => out.extend("\\f".chars().map(u32::from)),
                0x0a => out.extend("\\n".chars().map(u32::from)),
                0x0d => out.extend("\\r".chars().map(u32::from)),
                0x09 => out.extend("\\t".chars().map(u32::from)),
                c if c < 0x20 => out.extend(format!("\\u{c:04x}").chars().map(u32::from)),
                c => out.push(c),
            }
        }
        out.push(u32::from('"'));
        return;
    }
    if let Some(dict) = as_dict(value) {
        out.push(u32::from('{'));
        for (i, (k, v)) in dict.entries().into_iter().enumerate() {
            if i > 0 {
                out.push(u32::from(','));
            }
            write_json(out, &k);
            out.push(u32::from(':'));
            write_json(out, v);
        }
        out.push(u32::from('}'));
        return;
    }
    if let Some(items) = marker_array(value, "$tuple") {
        out.push(u32::from('['));
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push(u32::from(','));
            }
            write_json(out, item);
        }
        out.push(u32::from(']'));
        return;
    }
    match value {
        Value::Null => out.extend("null".chars().map(u32::from)),
        Value::Bool(b) => out.extend(if *b { "true" } else { "false" }.chars().map(u32::from)),
        Value::Number(n) => {
            let text = if let Some(i) = n.as_i64().filter(|_| !n.is_f64()) {
                i.to_string()
            } else if let Some(u) = n.as_u64().filter(|_| !n.is_f64()) {
                u.to_string()
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f == f.trunc() && f.abs() < 1e16 {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            };
            out.extend(text.chars().map(u32::from));
        }
        Value::Array(items) => {
            out.push(u32::from('['));
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(u32::from(','));
                }
                write_json(out, item);
            }
            out.push(u32::from(']'));
        }
        Value::Object(o) => {
            if let Some(inner) = o.get("$num")
                && let Some(f) = inner.as_str().and_then(num_marker)
            {
                let text = if f.is_nan() {
                    "NaN".to_string()
                } else if f.is_infinite() {
                    if f > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
                } else {
                    format!("{f}")
                };
                out.extend(text.chars().map(u32::from));
                return;
            }
            out.extend("null".chars().map(u32::from));
        }
        Value::String(_) => {}
    }
}
