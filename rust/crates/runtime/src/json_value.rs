//! JSON-value checks and freezing.

use serde_json::{Map, Value};

use super::errors::{self, marker};

/// The class name of an encoded instance (`{"$object": Name, "attrs": {...}}`).
pub fn instance_name_of(map: &Map<String, Value>) -> Option<String> {
    if map.len() != 2 || !map.get("attrs").is_some_and(Value::is_object) {
        return None;
    }
    match map.get("$object")? {
        Value::String(name) => Some(name.clone()),
        Value::Object(desc) => desc.get("name").and_then(Value::as_str).map(str::to_string),
        _ => None,
    }
}

/// The `$object` instance name of an encoded object, if it has one.
#[must_use]
pub fn instance_name(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => instance_name_of(map),
        _ => None,
    }
}

/// The product type name of an encoded value.
#[must_use]
pub fn type_name(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(_) => "boolean".to_string(),
        Value::Number(n) => {
            if n.is_f64() {
                "number".to_string()
            } else {
                "integer".to_string()
            }
        }
        Value::String(_) => "string".to_string(),
        Value::Array(_) => "array".to_string(),
        Value::Object(map) => object_type_name(map),
    }
}

fn object_type_name(map: &Map<String, Value>) -> String {
    if let Some(name) = instance_name_of(map) {
        return name;
    }
    if map.len() == 1
        && let Some((key, inner)) = map.iter().next()
    {
        return match key.as_str() {
            "$tuple" => "tuple".to_string(),
            "$set" => "set".to_string(),
            "$bytes" => "bytes".to_string(),
            "$int" => "integer".to_string(),
            "$num" | "$float" => "number".to_string(),
            "$utf16" | "$codepoints" => "string".to_string(),
            "$undefined" => "null".to_string(),
            "$datetime" => "datetime".to_string(),
            "$date" => "date".to_string(),
            "$time" => "time".to_string(),
            "$timedelta" => "timedelta".to_string(),
            "$decimal" => "decimal".to_string(),
            "$fraction" => "fraction".to_string(),
            "$uuid" => "uuid".to_string(),
            "$complex" => "complex".to_string(),
            "$range" => "range".to_string(),
            "$path" => "path".to_string(),
            "$repr" => inner.as_str().unwrap_or("object").to_string(),
            _ => "object".to_string(),
        };
    }
    if map.len() == 2
        && let (Some(Value::String(name)), Some(Value::String(_))) =
            (map.get("$repr"), map.get("text"))
    {
        return name.clone();
    }
    "object".to_string()
}

/// Whether a `serde_json::Value` is a value that `is_json_value` accepts.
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

fn is_tagged_dict(value: &Value) -> bool {
    match value {
        Value::Object(o) => match marker(o) {
            Some(("$object", inner)) if inner.is_object() => true,
            Some(_) => false,
            None => true,
        },
        _ => false,
    }
}

/// Whether a value is an object with finite JSON values and no marker wrapper other than `$object`.
pub fn is_json_object(value: Value) -> errors::Result<Value> {
    Ok(Value::Bool(is_tagged_dict(&value) && is_json_value(&value)))
}

fn repr_string(text: &str) -> String {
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

fn repr_float(x: f64) -> String {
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
        // Plain decimals are written without an exponent in this range.
        return format!("{x}");
    }
    raw
}

fn repr_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => match n.as_i64() {
            Some(i) if !n.is_f64() => i.to_string(),
            _ => match n.as_u64() {
                Some(u) if !n.is_f64() => u.to_string(),
                _ => repr_float(n.as_f64().unwrap_or(f64::NAN)),
            },
        },
        Value::String(s) => repr_string(s),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(repr_value).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(o) => {
            if let Some(("$int", Value::String(digits))) = marker(o) {
                return digits.clone();
            }
            let inner: Vec<String> = o
                .iter()
                .map(|(k, v)| format!("{}: {}", repr_string(k), repr_value(v)))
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
                .map(|(k, v)| format!("{}: {}", repr_string(k), frozen_repr(v)))
                .collect();
            format!("mappingproxy({{{}}})", inner.join(", ")) // The mappingproxy repr prefix is part of the encoded repr contract
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(frozen_repr).collect();
            match inner.len() {
                0 => "()".to_string(),
                1 => format!("({},)", inner[0]),
                _ => format!("({})", inner.join(", ")),
            }
        }
        other => repr_value(other),
    }
}

/// Freeze an object with finite JSON values and no marker wrapper other than `$object` into its `mappingproxy` `$repr` form.
pub fn freeze_object(value: Value) -> errors::Result<Value> {
    if !(is_tagged_dict(&value) && is_json_value(&value)) {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            "expected a finite JSON object with string keys",
        ));
    }
    let text = frozen_repr(&value);
    Ok(serde_json::json!({"$repr": "mappingproxy", "text": text})) // The mappingproxy type name is part of the encoded repr contract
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

/// Encode bytes as the `$bytes` marker value (`{"$bytes": [b0, b1, ...]}`).
pub fn bytes_value(data: &[u8]) -> Value {
    Value::Object(Map::from_iter([(
        "$bytes".to_string(),
        Value::Array(data.iter().map(|&byte| Value::from(byte)).collect()),
    )]))
}

/// Decode a `$bytes` marker value back to bytes.
///
/// Returns `None` unless the value is an object with exactly one key `$bytes`
/// whose value is an array of integers in `0..=255`.
pub fn bytes_from_value(value: &Value) -> Option<Vec<u8>> {
    let Value::Object(map) = value else {
        return None;
    };
    if map.len() != 1 {
        return None;
    }
    let Value::Array(items) = map.get("$bytes")? else {
        return None;
    };
    items
        .iter()
        .map(|item| match item {
            Value::Number(number) => number.as_u64().and_then(|v| u8::try_from(v).ok()),
            _ => None,
        })
        .collect()
}

/// Encode a tuple as the `$tuple` marker value (`{"$tuple": [item, ...]}`).
pub fn tuple_value(items: Vec<Value>) -> Value {
    Value::Object(Map::from_iter([(
        "$tuple".to_string(),
        Value::Array(items),
    )]))
}

/// Read the items of a `$tuple` marker value.
///
/// Returns `None` unless the value is an object with exactly one key `$tuple`
/// whose value is an array.
pub fn tuple_items(value: &Value) -> Option<&[Value]> {
    let Value::Object(map) = value else {
        return None;
    };
    if map.len() != 1 {
        return None;
    }
    map.get("$tuple")?.as_array().map(Vec::as_slice)
}

/// Convert `$tuple` markers and `$object` wrappers in an encoded value back to plain values.
pub fn thaw_value(value: Value) -> errors::Result<Value> {
    Ok(thaw(&value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_values_and_objects_follow_the_encoded_checks() {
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
            "InvalidTypeError: expected a finite JSON object with string keys"
        );
        assert_eq!(
            thaw_value(json!({"a": ["b", 1]})).unwrap(),
            json!({"a": ["b", 1]})
        );
    }

    #[test]
    fn type_name_uses_product_vocabulary() {
        assert_eq!(type_name(&Value::Null), "null");
        assert_eq!(type_name(&json!(true)), "boolean");
        assert_eq!(type_name(&json!(1)), "integer");
        assert_eq!(type_name(&json!(1.5)), "number");
        assert_eq!(type_name(&json!("x")), "string");
        assert_eq!(type_name(&json!([1])), "array");
        assert_eq!(type_name(&json!({"a": 1})), "object");
        assert_eq!(type_name(&json!({"$int": "1"})), "integer");
        assert_eq!(type_name(&json!({"$num": "1.5"})), "number");
        assert_eq!(type_name(&json!({"$utf16": [65]})), "string");
        assert_eq!(type_name(&json!({"$undefined": true})), "null");
        assert_eq!(type_name(&json!({"$path": "/x"})), "path");
        assert_eq!(type_name(&json!({"$tuple": [1]})), "tuple");
        assert_eq!(type_name(&json!({"$set": [1]})), "set");
        assert_eq!(type_name(&json!({"$bytes": [1]})), "bytes");
        assert_eq!(type_name(&json!({"$float": "1.5"})), "number");
        assert_eq!(type_name(&json!({"$codepoints": [65]})), "string");
        assert_eq!(type_name(&json!({"$dict": []})), "object");
        assert_eq!(type_name(&json!({"$cycle": true})), "object");
        assert_eq!(type_name(&json!({"$datetime": "x"})), "datetime");
        assert_eq!(type_name(&json!({"$date": "x"})), "date");
        assert_eq!(type_name(&json!({"$time": "x"})), "time");
        assert_eq!(type_name(&json!({"$timedelta": 1})), "timedelta");
        assert_eq!(type_name(&json!({"$decimal": "1"})), "decimal");
        assert_eq!(type_name(&json!({"$fraction": "1/2"})), "fraction");
        assert_eq!(type_name(&json!({"$uuid": "x"})), "uuid");
        assert_eq!(type_name(&json!({"$complex": [1, 2]})), "complex");
        assert_eq!(type_name(&json!({"$range": [0, 1]})), "range");
        assert_eq!(
            type_name(&json!({"$repr": "mappingproxy", "text": "x"})),
            "mappingproxy"
        );
        assert_eq!(type_name(&json!({"$repr": 1})), "object");
        assert_eq!(
            type_name(&json!({"$object": "InputDiagnostic", "attrs": {}})),
            "InputDiagnostic"
        );
        assert_eq!(
            type_name(&json!({"$object": {"name": "Descriptor"}, "attrs": {}})),
            "Descriptor"
        );
        assert_eq!(type_name(&json!({"$object": {"$int": "1"}})), "object");
    }

    #[test]
    fn bytes_marker_round_trips_and_rejects_malformed_values() {
        assert_eq!(bytes_value(&[]), json!({"$bytes": []}));
        assert_eq!(
            bytes_value(&[0, 127, 255]),
            json!({"$bytes": [0, 127, 255]})
        );
        assert_eq!(
            bytes_from_value(&bytes_value(&[0, 127, 255])),
            Some(vec![0, 127, 255])
        );
        assert_eq!(bytes_from_value(&json!({"$bytes": []})), Some(Vec::new()));
        for bad in [
            json!(null),
            json!([1, 2]),
            json!("bytes"),
            json!({}),
            json!({"$bytes": "abc"}),
            json!({"$bytes": {}}),
            json!({"$bytes": [1], "extra": true}),
            json!({"$bytes": [256]}),
            json!({"$bytes": [-1]}),
            json!({"$bytes": [1.5]}),
            json!({"$bytes": ["1"]}),
            json!({"$bytes": [null]}),
        ] {
            assert_eq!(bytes_from_value(&bad), None, "accepted {bad}");
        }
    }

    #[test]
    fn tuple_marker_builds_and_reads_only_the_single_key_shape() {
        let value = tuple_value(vec![json!(1), json!("a")]);
        assert_eq!(value, json!({"$tuple": [1, "a"]}));
        assert_eq!(tuple_items(&value), Some([json!(1), json!("a")].as_slice()));
        assert_eq!(tuple_items(&tuple_value(vec![])), Some([].as_slice()));
        for bad in [
            json!(null),
            json!([1, 2]),
            json!({}),
            json!({"$tuple": "x"}),
            json!({"$tuple": {}}),
            json!({"$tuple": [1], "extra": true}),
        ] {
            assert_eq!(tuple_items(&bad), None, "accepted {bad}");
        }
    }
}
