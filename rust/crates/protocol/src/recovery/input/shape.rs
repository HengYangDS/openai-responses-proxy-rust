//! Structural shape projection for rejected Responses inputs.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::replay::items;
use crate::replay::values::{as_dict, as_list, is_str_value, str_equals, string_points};

const SHAPE_DEPTH_LIMIT: usize = 6;
const SHAPE_ENTRY_LIMIT: usize = 32;
const ROLES: [&str; 4] = ["system", "developer", "user", "assistant"];
pub(super) const KNOWN_CONTENT_TYPES: [&str; 7] = [
    "input_text",
    "output_text",
    "input_image",
    "input_file",
    "input_audio",
    "refusal",
    "encrypted_content",
];

pub(super) fn known_item_types() -> Vec<String> {
    items::item_types()
        .get("$set")
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(string_points)
                .map(|p| p.into_iter().filter_map(char::from_u32).collect::<String>())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn closed_label(value: Option<&Value>, known: &[String]) -> String {
    if let Some(value) = value
        && is_str_value(value)
        && known.iter().any(|name| str_equals(value, name))
    {
        return known
            .iter()
            .find(|name| str_equals(value, name))
            .cloned()
            .unwrap_or_else(|| "unknown".to_string());
    }
    unknown_label(value)
}

pub(super) fn unknown_label(value: Option<&Value>) -> String {
    match value {
        Some(value) if is_str_value(value) => "unknown".to_string(),
        Some(value) => value_kind(value).to_string(),
        None => "null".to_string(),
    }
}

pub(super) fn value_kind(value: &Value) -> &'static str {
    if string_points(value).is_some() {
        return "str";
    }
    if as_dict(value).is_some() {
        return "dict";
    }
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::Array(_) => "list",
        Value::Object(o) if o.len() == 1 => {
            let Some((key, _)) = o.iter().next() else {
                return "other";
            };
            match key.as_str() {
                "$int" | "$float" | "$num" => "number",
                "$bytes" => "bytes",
                "$tuple" => "tuple",
                "$set" => "set",
                "$dict" => "dict",
                _ => "other",
            }
        }
        _ => "other",
    }
}

pub(super) fn size_bucket(size: usize) -> &'static str {
    if size == 0 {
        "0"
    } else if size == 1 {
        "1"
    } else if size <= 4 {
        "2-4"
    } else if size <= 16 {
        "5-16"
    } else {
        "17+"
    }
}

pub(super) fn presence(present: bool) -> &'static str {
    if present { "present" } else { "absent" }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Shape {
    Str(String),
    Tuple(Vec<Shape>),
}

impl Shape {
    fn repr_text(&self) -> String {
        match self {
            Shape::Str(text) => format!("'{text}'"),
            Shape::Tuple(items) => {
                if items.is_empty() {
                    return "()".to_string();
                }
                let inner: Vec<String> = items.iter().map(Shape::repr_text).collect();
                if items.len() == 1 {
                    format!("({},)", inner.join(", "))
                } else {
                    format!("({})", inner.join(", "))
                }
            }
        }
    }

    pub(super) fn to_value(&self) -> Value {
        match self {
            Shape::Str(text) => Value::String(text.clone()),
            Shape::Tuple(items) => Value::Array(items.iter().map(Shape::to_value).collect()),
        }
    }
}

pub(super) fn bounded(entries: std::collections::BTreeSet<Shape>) -> Shape {
    let mut ordered: Vec<Shape> = entries.into_iter().collect();
    ordered.sort_by_key(Shape::repr_text);
    let truncated = ordered.len() > SHAPE_ENTRY_LIMIT;
    ordered.truncate(SHAPE_ENTRY_LIMIT);
    Shape::Tuple(vec![
        Shape::Tuple(ordered),
        Shape::Str(presence(truncated).to_string()),
    ])
}

pub(super) fn shape(value: &Value, depth: usize, known_items: &[String]) -> Shape {
    if depth >= SHAPE_DEPTH_LIMIT {
        return Shape::Tuple(vec![
            Shape::Str("truncated".to_string()),
            Shape::Str(value_kind(value).to_string()),
        ]);
    }
    if let Some(items) = as_list(value) {
        let entries: std::collections::BTreeSet<Shape> = items
            .iter()
            .map(|item| shape(item, depth + 1, known_items))
            .collect();
        return Shape::Tuple(vec![
            Shape::Str("list".to_string()),
            Shape::Str(size_bucket(items.len()).to_string()),
            bounded(entries),
        ]);
    }
    let Some(dict) = as_dict(value) else {
        return Shape::Str(value_kind(value).to_string());
    };
    let mut entries: std::collections::BTreeSet<Shape> = std::collections::BTreeSet::new();
    let mut known_fields: usize = 0;
    for (key, item) in dict.entries() {
        let key_text = string_points(&key)
            .map(|p| p.into_iter().filter_map(char::from_u32).collect::<String>())
            .unwrap_or_default();
        if key_text == "type" || key_text == "role" {
            known_fields += 1;
        }
        let entry = if key_text == "type" {
            let mut known = known_items.to_vec();
            known.extend(KNOWN_CONTENT_TYPES.iter().map(|s| (*s).to_string()));
            Shape::Tuple(vec![
                Shape::Str("type".to_string()),
                Shape::Str(closed_label(Some(item), &known)),
            ])
        } else if key_text == "role" {
            let role = ROLES
                .iter()
                .find(|role| str_equals(item, role))
                .map(|role| (*role).to_string())
                .unwrap_or_else(|| "unknown".to_string());
            Shape::Tuple(vec![Shape::Str("role".to_string()), Shape::Str(role)])
        } else {
            Shape::Tuple(vec![
                Shape::Str("field".to_string()),
                shape(item, depth + 1, known_items),
            ])
        };
        entries.insert(entry);
    }
    Shape::Tuple(vec![
        Shape::Str("dict".to_string()),
        Shape::Str(size_bucket(known_fields).to_string()),
        Shape::Str(presence(dict.len() > known_fields).to_string()),
        bounded(entries),
    ])
}

pub(super) fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
