//! JSON-value checks and freezing, ported from `json_value.py`.

use serde_json::Value;

use super::errors::marker;

/// Whether a `serde_json::Value` stands for a Python value that `is_json_value` accepts.
fn is_json_value(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => true,
        Value::Number(_) => true,
        Value::Array(items) => items.iter().all(is_json_value),
        Value::Object(o) => {
            if let Some((key, inner)) = marker(o) {
                return match key {
                    "$num" => !matches!(inner.as_str(), Some("NaN" | "Infinity" | "-Infinity")),
                    "$float" => inner
                        .as_str()
                        .and_then(|s| s.parse::<f64>().ok())
                        .is_some_and(f64::is_finite),
                    "$int" | "$utf16" | "$codepoints" => true,
                    "$object" if inner.is_object() => inner
                        .as_object()
                        .is_some_and(|d| d.values().all(is_json_value)),
                    _ => false,
                };
            }
            o.values().all(is_json_value)
        }
    }
}

fn is_python_dict(value: &Value) -> bool {
    match value {
        Value::Object(o) => match marker(o) {
            Some(("$object", inner)) if inner.is_object() => true,
            Some(_) => false,
            None => true,
        },
        _ => false,
    }
}

/// Port of `is_json_object` (`json_value.py:33`).
pub fn is_json_object(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(is_python_dict(&value) && is_json_value(&value)))
}

fn py_repr_string(text: &str) -> String {
    let has_single = text.contains('\'');
    let has_double = text.contains('"');
    let quote = if has_single && !has_double { '"' } else { '\'' };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr_float(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let raw = format!("{x:?}");
    if let Some((mantissa, exponent)) = raw.split_once('e') {
        let exp: i32 = exponent.parse().unwrap_or(0);
        if !(-4..16).contains(&exp) {
            let sign = if exp >= 0 { "+" } else { "-" };
            return format!("{mantissa}e{sign}{:02}", exp.abs());
        }
        // Python writes plain decimals in this range.
        return format!("{x}");
    }
    raw
}

fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => match n.as_i64() {
            Some(i) if !n.is_f64() => i.to_string(),
            _ => match n.as_u64() {
                Some(u) if !n.is_f64() => u.to_string(),
                _ => py_repr_float(n.as_f64().unwrap_or(f64::NAN)),
            },
        },
        Value::String(s) => py_repr_string(s),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(o) => {
            if let Some(("$int", Value::String(digits))) = marker(o) {
                return digits.clone();
            }
            let inner: Vec<String> = o
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_string(k), py_repr(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn frozen_repr(value: &Value) -> String {
    match value {
        Value::Object(o) => {
            let inner: Vec<String> = o
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_string(k), frozen_repr(v)))
                .collect();
            format!("mappingproxy({{{}}})", inner.join(", ")) // recorded-literal: MappingProxyType's repr prefix comes from CPython
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(frozen_repr).collect();
            match inner.len() {
                0 => "()".to_string(),
                1 => format!("({},)", inner[0]),
                _ => format!("({})", inner.join(", ")),
            }
        }
        other => py_repr(other),
    }
}

/// Port of `freeze_object` (`json_value.py:38`).
pub fn freeze_object(value: Value) -> Result<Value, String> {
    if !(is_python_dict(&value) && is_json_value(&value)) {
        return Err("TypeError: expected a finite JSON object with string keys".to_string());
    }
    let text = frozen_repr(&value);
    Ok(serde_json::json!({"$repr": "mappingproxy", "text": text})) // recorded-literal: MappingProxyType's type name comes from CPython
}

fn thaw(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(thaw).collect()),
        Value::Object(o) => {
            if let Some((key, inner)) = marker(o) {
                return match key {
                    "$tuple" => Value::Array(
                        inner
                            .as_array()
                            .map(|items| items.iter().map(thaw).collect())
                            .unwrap_or_default(),
                    ),
                    "$object" if inner.is_object() => thaw(inner),
                    _ => value.clone(),
                };
            }
            Value::Object(o.iter().map(|(k, v)| (k.clone(), thaw(v))).collect())
        }
        other => other.clone(),
    }
}

/// Port of `thaw_value` (`json_value.py:53`).
pub fn thaw_value(value: Value) -> Result<Value, String> {
    Ok(thaw(&value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_values_and_objects_follow_the_python_checks() {
        assert_eq!(
            is_json_object(json!({"a": [1, true, null]})).unwrap(),
            json!(true)
        );
        assert_eq!(is_json_object(json!([1])).unwrap(), json!(false));
        assert_eq!(
            is_json_object(json!({"$num": "NaN"})).unwrap(),
            json!(false)
        );
        assert_eq!(
            is_json_object(json!({"$object": {"$num": "-0"}})).unwrap(),
            json!(true)
        );
        assert_eq!(
            is_json_object(json!({"$tuple": [1]})).unwrap(),
            json!(false)
        );
    }

    #[test]
    fn freeze_reports_mappingproxy_and_thaw_copies() {
        let frozen = freeze_object(json!({"a": {"b": "c"}})).unwrap();
        assert_eq!(
            frozen,
            json!({"$repr": "mappingproxy", "text": "mappingproxy({'a': mappingproxy({'b': 'c'})})"})
        );
        assert_eq!(
            freeze_object(json!([3, 1, 2])).unwrap_err(),
            "TypeError: expected a finite JSON object with string keys"
        );
        assert_eq!(
            thaw_value(json!({"a": ["b", 1]})).unwrap(),
            json!({"a": ["b", 1]})
        );
    }
}
