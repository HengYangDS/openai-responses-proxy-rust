//! Python-dict helpers over ordered key/value entries.

use replay_rs::port::pyval::{as_dict, py_eq, py_str_equals};
use serde_json::{Map, Value, json as sj_json};

use super::json;

pub fn entries_of(value: &Value) -> Option<Vec<(Value, Value)>> {
    let dict = as_dict(value)?;
    Some(
        dict.entries()
            .into_iter()
            .map(|(k, v)| (k, v.clone()))
            .collect(),
    )
}

pub fn dict_get<'a>(entries: &'a [(Value, Value)], key: &str) -> Option<&'a Value> {
    entries
        .iter()
        .find(|(k, _)| py_str_equals(k, key))
        .map(|(_, v)| v)
}

pub fn dict_contains(entries: &[(Value, Value)], key: &str) -> bool {
    entries.iter().any(|(k, _)| py_str_equals(k, key))
}

pub fn dict_insert(entries: &mut Vec<(Value, Value)>, key: Value, value: Value) {
    if let Some((_, slot)) = entries.iter_mut().find(|(k, _)| py_eq(k, &key)) {
        *slot = value;
    } else {
        entries.push((key, value));
    }
}

pub fn set(entries: &mut Vec<(Value, Value)>, key: &str, value: Value) {
    dict_insert(entries, Value::String(key.to_string()), value);
}

pub fn dict_remove(entries: &mut Vec<(Value, Value)>, key: &str) {
    entries.retain(|(k, _)| !py_str_equals(k, key));
}

pub fn dict_to_value(entries: &[(Value, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        let Value::String(text) = key else {
            let pairs: Vec<Value> = entries
                .iter()
                .map(|(k, v)| Value::Array(vec![k.clone(), v.clone()]))
                .collect();
            return sj_json!({"$dict": pairs});
        };
        map.insert(text.clone(), value.clone());
    }
    json::dict_value(map)
}

pub fn dicts_equal(a: &[(Value, Value)], b: &[(Value, Value)]) -> bool {
    a.len() == b.len()
        && a.iter().all(|(ka, va)| {
            b.iter()
                .find(|(kb, _)| py_eq(ka, kb))
                .is_some_and(|(_, vb)| py_eq(va, vb))
        })
}

pub fn map_of(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}
