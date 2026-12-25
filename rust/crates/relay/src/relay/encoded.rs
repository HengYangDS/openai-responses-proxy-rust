//! Encoded values: type names, dicts, attributes and errors.

use crate::protocol::replay::values::string_points;
use crate::runtime::errors;
use serde_json::{Map, Value, json};

pub fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

pub fn strip_space(text: &str) -> String {
    text.trim_matches(is_space).to_string()
}

/// The text of an encoded string value, including the lone-surrogate markers.
pub fn str_text(value: &Value) -> Option<String> {
    let points = string_points(value)?;
    points.into_iter().map(char::from_u32).collect()
}

pub fn is_str(value: &Value) -> bool {
    string_points(value).is_some()
}

pub fn str_equals(value: &Value, text: &str) -> bool {
    string_points(value)
        .is_some_and(|points| points == text.chars().map(u32::from).collect::<Vec<_>>())
}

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

pub fn instance_name(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => instance_name_of(map),
        _ => None,
    }
}

pub fn is_instance(value: &Value) -> bool {
    instance_name(value).is_some()
}

/// The type name of an encoded value.
pub fn type_name(value: &Value) -> String {
    match value {
        Value::Null => "NoneType".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Number(n) => {
            if n.is_f64() {
                "float".to_string()
            } else {
                "int".to_string()
            }
        }
        Value::String(_) => "str".to_string(),
        Value::Array(_) => "list".to_string(),
        Value::Object(map) => object_type_name(map),
    }
}

fn object_type_name(map: &Map<String, Value>) -> String {
    if let Some(name) = instance_name_of(map) {
        return name;
    }
    if map.len() == 1 {
        let Some((key, inner)) = map.iter().next() else {
            return "dict".to_string();
        };
        return match key.as_str() {
            "$tuple" => "tuple".to_string(),
            "$set" => "set".to_string(),
            "$bytes" => "bytes".to_string(),
            "$dict" | "$object" | "$cycle" => "dict".to_string(),
            "$int" => "int".to_string(),
            "$num" | "$float" => "float".to_string(),
            "$utf16" | "$codepoints" => "str".to_string(),
            "$undefined" => "NoneType".to_string(),
            "$datetime" => "datetime".to_string(),
            "$date" => "date".to_string(),
            "$time" => "time".to_string(),
            "$timedelta" => "timedelta".to_string(),
            "$decimal" => "Decimal".to_string(),
            "$fraction" => "Fraction".to_string(),
            "$uuid" => "UUID".to_string(),
            "$complex" => "complex".to_string(),
            "$range" => "range".to_string(),
            "$path" => "PosixPath".to_string(),
            "$repr" => inner.as_str().unwrap_or("object").to_string(),
            _ => "dict".to_string(),
        };
    }
    if map.len() == 2
        && let (Some(Value::String(name)), Some(Value::String(_))) =
            (map.get("$repr"), map.get("text"))
    {
        return name.clone();
    }
    "dict".to_string()
}

pub fn attr_error(value: &Value, name: &str) -> String {
    errors::labelled(
        errors::MISSING_ATTRIBUTE,
        &format!("'{}' object has no attribute '{}'", type_name(value), name),
    )
}

pub fn setattr_error(value: &Value, name: &str) -> String {
    errors::labelled(
        errors::MISSING_ATTRIBUTE,
        &format!(
            "'{}' object has no attribute '{}' and no __dict__ for setting new attributes",
            type_name(value),
            name
        ),
    )
}

/// Attribute lookup on an encoded value: only encoded instance fields are readable.
pub fn get_attr(value: &Value, name: &str) -> Result<Value, String> {
    if let Value::Object(map) = value
        && is_instance(value)
        && let Some(Value::Object(attrs)) = map.get("attrs")
        && let Some(found) = attrs.get(name)
    {
        return Ok(found.clone());
    }
    Err(attr_error(value, name))
}

pub fn has_attr(value: &Value, name: &str) -> bool {
    if let Value::Object(map) = value
        && is_instance(value)
        && let Some(Value::Object(attrs)) = map.get("attrs")
    {
        return attrs.contains_key(name);
    }
    false
}

/// Attribute assignment: an encoded instance has a dictionary; every other scalar has none.
pub fn set_attr(value: &mut Value, name: &str, item: Value) -> Result<(), String> {
    if is_instance(value)
        && let Value::Object(map) = value
        && let Some(Value::Object(attrs)) = map.get_mut("attrs")
    {
        attrs.insert(name.to_string(), item);
        return Ok(());
    }
    Err(setattr_error(value, name))
}

/// The entries of a dict-like encoded value, in insertion order.
pub fn dict_entries(value: &Value) -> Option<Vec<(Value, Value)>> {
    let Value::Object(map) = value else {
        return None;
    };
    if instance_name_of(map).is_some() {
        return None;
    }
    if map.len() == 1 {
        if let Some(Value::Array(pairs)) = map.get("$dict") {
            let mut entries = Vec::with_capacity(pairs.len());
            for pair in pairs {
                let pair = pair.as_array()?;
                let [key, item] = pair.as_slice() else {
                    return None;
                };
                entries.push((key.clone(), item.clone()));
            }
            return Some(entries);
        }
        if let Some(Value::Object(inner)) = map.get("$object") {
            return Some(
                inner
                    .iter()
                    .map(|(k, v)| (Value::String(k.clone()), v.clone()))
                    .collect(),
            );
        }
    }
    if map.len() == 2 && map.contains_key("$repr") && map.contains_key("text") {
        return None;
    }
    Some(
        map.iter()
            .map(|(k, v)| (Value::String(k.clone()), v.clone()))
            .collect(),
    )
}

/// Equality for the scalar keys that dictionary lookups compare.
pub fn value_eq(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Bool(a), Value::Number(b)) | (Value::Number(b), Value::Bool(a)) => {
            b.as_f64().is_some_and(|n| n == if *a { 1.0 } else { 0.0 })
        }
        (Value::Number(a), Value::Number(b)) => match (a.as_i64(), b.as_i64()) {
            (Some(x), Some(y)) if !a.is_f64() && !b.is_f64() => x == y,
            _ => a.as_f64() == b.as_f64(),
        },
        (Value::String(a), Value::String(b)) => a == b,
        _ => {
            matches!((str_text(left), str_text(right)), (Some(a), Some(b)) if a == b)
        }
    }
}

pub fn dict_get_opt(value: &Value, key: &str) -> Result<Option<Value>, String> {
    let entries = dict_entries(value).ok_or_else(|| attr_error(value, "get"))?;
    let wanted = Value::String(key.to_string());
    Ok(entries
        .into_iter()
        .find(|(k, _)| value_eq(k, &wanted))
        .map(|(_, v)| v))
}

/// Membership of `name` in an encoded container value.
pub fn contains(value: &Value, name: &str) -> Result<bool, String> {
    if let Some(entries) = dict_entries(value) {
        let wanted = Value::String(name.to_string());
        return Ok(entries.iter().any(|(k, _)| value_eq(k, &wanted)));
    }
    match value {
        Value::String(_) => Ok(str_text(value).is_some_and(|text| text.contains(name))),
        Value::Array(items) => {
            let wanted = Value::String(name.to_string());
            Ok(items.iter().any(|item| value_eq(item, &wanted)))
        }
        Value::Object(map) if map.len() == 1 => {
            let entry = map.iter().next().map(|(k, v)| (k.as_str(), v));
            match entry {
                Some(("$tuple" | "$set", Value::Array(items))) => {
                    let wanted = Value::String(name.to_string());
                    Ok(items.iter().any(|item| value_eq(item, &wanted)))
                }
                _ => Err(not_iterable(value)),
            }
        }
        _ => Err(not_iterable(value)),
    }
}

fn not_iterable(value: &Value) -> String {
    errors::labelled(
        errors::INVALID_TYPE,
        &format!("argument of type '{}' is not iterable", type_name(value)),
    )
}

pub fn dict_items(value: &Value) -> Result<Vec<(Value, Value)>, String> {
    dict_entries(value).ok_or_else(|| attr_error(value, "items"))
}

pub fn as_int(value: &Value) -> Option<i128> {
    match value {
        Value::Number(n) if !n.is_f64() => n.as_i64().map(i128::from),
        Value::Object(map) if map.len() == 1 => map.get("$int")?.as_str()?.parse().ok(),
        _ => None,
    }
}

pub fn as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::Object(map) if map.len() == 1 => {
            let key = map.keys().next()?.as_str();
            let inner = map.values().next()?;
            match key {
                "$num" => match inner.as_str()? {
                    "Infinity" => Some(f64::INFINITY),
                    "-Infinity" => Some(f64::NEG_INFINITY),
                    "-0" => Some(-0.0),
                    _ => Some(f64::NAN),
                },
                "$float" => inner.as_str()?.parse().ok(),
                "$int" => inner.as_str()?.parse::<f64>().ok(),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => {
            if map.len() == 1 {
                let entry = map.iter().next().map(|(k, v)| (k.as_str(), v));
                match entry {
                    Some(("$undefined", _)) => return false,
                    Some(("$tuple" | "$set", Value::Array(items))) => {
                        return !items.is_empty();
                    }
                    Some(("$bytes", Value::Array(items))) => {
                        return !items.is_empty();
                    }
                    Some(("$int", _)) => return as_int(value).is_none_or(|i| i != 0),
                    Some(("$num" | "$float", _)) => {
                        return as_float(value).is_none_or(|f| f != 0.0);
                    }
                    _ => {}
                }
            }
            if let Some(entries) = dict_entries(value) {
                return !entries.is_empty();
            }
            true
        }
    }
}

pub fn error_json(kind: &str, message: &str, args: Option<Value>) -> String {
    let mut error = Map::new();
    error.insert("type".to_string(), json!(kind));
    error.insert("message".to_string(), json!(message));
    if let Some(args) = args {
        error.insert("args".to_string(), args);
    }
    json!({"$error": error}).to_string()
}
