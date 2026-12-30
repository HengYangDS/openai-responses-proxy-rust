//! `format_diagnostic` over encoded `InputDiagnostic` instances.

use crate::replay::values::{DictRef, as_dict, string_points, truthy};
use openai_responses_proxy_rust_runtime::errors;
use serde_json::Value;

use super::deps::type_name;
use super::json::float_repr;

const FLAGS: [&str; 8] = [
    "matched_pairs",
    "unmatched_calls",
    "unmatched_outputs",
    "outputs_before_calls",
    "duplicate_calls",
    "duplicate_outputs",
    "missing_call_ids",
    "mismatched_output_types",
];

fn pts(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}

fn push(out: &mut Vec<u32>, text: &str) {
    out.extend(text.chars().map(u32::from));
}

pub(crate) fn format_diagnostic(diagnostic: &Value) -> errors::Result<String> {
    let (class_name, attrs) = instance(diagnostic).ok_or_else(|| {
        errors::labelled(
            errors::MISSING_ATTRIBUTE,
            &format!(
                "value of type '{}' has no attribute 'input_items_bucket'",
                type_name(diagnostic)
            ),
        )
    })?;
    let field = |name: &str| -> errors::Result<&Value> {
        attrs.get(name).ok_or_else(|| {
            errors::labelled(
                errors::MISSING_ATTRIBUTE,
                &format!("value of type '{class_name}' has no attribute '{name}'"),
            )
        })
    };
    let mut fields = vec![
        join_field(
            "input_items_bucket",
            text_points(field("input_items_bucket")?)?,
        ),
        join_field("item_types", format_counts(field("item_types")?)?),
        join_field("content_types", format_counts(field("content_types")?)?),
    ];
    for flag in FLAGS {
        let value = if truthy(field(flag)?) {
            "present"
        } else {
            "absent"
        };
        fields.push(join_field(flag, pts(value)));
    }
    let reason = field("first_incompatible_reason")?;
    let reason = if truthy(reason) {
        text_points(reason)?
    } else {
        pts("-")
    };
    fields.push(join_field("first_incompatible_reason", reason));
    fields.push(join_field(
        "shape_sha256",
        text_points(field("shape_sha256")?)?,
    ));

    let mut joined = fields.join(&[u32::from(' ')][..]);
    joined.truncate(768);
    Ok(joined
        .into_iter()
        .map(|c| char::from_u32(c).unwrap_or('\u{FFFD}'))
        .collect())
}

fn join_field(key: &str, value: Vec<u32>) -> Vec<u32> {
    let mut part = pts(key);
    part.push(u32::from('='));
    part.extend(value);
    part
}

fn instance(value: &Value) -> Option<(String, DictRef<'_>)> {
    let Value::Object(outer) = value else {
        return None;
    };
    // A plain dict whose keys look like a marker is wrapped under `$object`; the nested
    // instance shape is the decoded `InputDiagnostic` that a string-form marker stands for.
    let nested = outer.len() == 1 && outer.contains_key("$object");
    let o = match (nested, outer.get("$object")) {
        (false, _) => outer,
        (true, Some(Value::Object(inner)))
            if inner.len() == 2 && inner.contains_key("$object") && inner.contains_key("attrs") =>
        {
            inner
        }
        (true, _) => return None,
    };
    if o.len() != 2 {
        return None;
    }
    let attrs = as_dict(o.get("attrs")?)?;
    let name = match o.get("$object")? {
        Value::String(name) => name.clone(),
        Value::Object(inner) => inner.get("name")?.as_str()?.to_string(),
        _ => return None,
    };
    Some((name, attrs))
}

fn format_counts(value: &Value) -> errors::Result<Vec<u32>> {
    let Some(dict) = as_dict(value) else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!("value of type '{}' is not iterable", type_name(value)),
        ));
    };
    let mut entries: Vec<(Vec<u32>, &Value)> = dict
        .entries()
        .into_iter()
        .map(|(key, item)| (string_points(&key).unwrap_or_default(), item))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if entries.is_empty() {
        return Ok(pts("-"));
    }
    let mut out: Vec<u32> = Vec::new();
    for (index, (key, item)) in entries.iter().enumerate() {
        if index > 0 {
            out.push(u32::from(','));
        }
        out.extend(key.iter().copied());
        out.push(u32::from(':'));
        out.extend(text_points(item)?);
    }
    Ok(out)
}

fn text_points(value: &Value) -> errors::Result<Vec<u32>> {
    if let Some(points) = string_points(value) {
        return Ok(points);
    }
    Ok(repr_points(value))
}

fn joined_seq(open: char, close: char, items: &[Value], trailing_comma: bool) -> Vec<u32> {
    let mut out = vec![u32::from(open)];
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            push(&mut out, ", ");
        }
        out.extend(repr_points(item));
    }
    if trailing_comma {
        out.push(u32::from(','));
    }
    out.push(u32::from(close));
    out
}

fn repr_points(value: &Value) -> Vec<u32> {
    if let Some(points) = string_points(value) {
        return str_repr(&points);
    }
    if let Some(dict) = as_dict(value) {
        let entries = dict.entries();
        if entries.is_empty() {
            return pts("{}");
        }
        let mut out = pts("{");
        for (index, (key, item)) in entries.iter().enumerate() {
            if index > 0 {
                push(&mut out, ", ");
            }
            out.extend(repr_points(key));
            push(&mut out, ": ");
            out.extend(repr_points(item));
        }
        out.push(u32::from('}'));
        return out;
    }
    if let Some(items) = tuple_like(value, "$tuple") {
        return joined_seq('(', ')', items, items.len() == 1);
    }
    if let Some(items) = tuple_like(value, "$set") {
        if items.is_empty() {
            return pts("set()");
        }
        return joined_seq('{', '}', items, false);
    }
    match value {
        Value::Null => pts("None"),
        Value::Bool(b) => pts(if *b { "True" } else { "False" }),
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.is_nan() {
                pts("nan")
            } else if f.is_infinite() {
                pts(if f > 0.0 { "inf" } else { "-inf" })
            } else {
                pts(&float_repr(f))
            }
        }
        Value::Number(n) => pts(&n.to_string()),
        Value::Array(items) => joined_seq('[', ']', items, false),
        Value::Object(o) => {
            if o.len() == 1 {
                let Some((key, inner)) = o.iter().next() else {
                    return pts("{}");
                };
                match key.as_str() {
                    "$int" => return pts(inner.as_str().unwrap_or("0")),
                    "$num" => {
                        let text = match inner.as_str().unwrap_or("") {
                            "NaN" => "nan".to_string(),
                            "Infinity" => "inf".to_string(),
                            "-Infinity" => "-inf".to_string(),
                            "-0" => "-0.0".to_string(),
                            other => float_repr(other.parse().unwrap_or(0.0)),
                        };
                        return pts(&text);
                    }
                    "$float" => {
                        let f = inner
                            .as_str()
                            .and_then(|s| s.parse::<f64>().ok())
                            .unwrap_or(0.0);
                        return pts(&float_repr(f));
                    }
                    "$bytes" => {
                        let bytes: Vec<String> = inner
                            .as_array()
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(|x| x.as_u64())
                                    .map(|b| format!("\\x{b:02x}"))
                                    .collect()
                            })
                            .unwrap_or_default();
                        return pts(&format!("b'{}'", bytes.join("")));
                    }
                    "$object" => return repr_points(inner),
                    _ => {}
                }
            }
            pts("{}")
        }
        Value::String(_) => Vec::new(),
    }
}

fn tuple_like<'a>(value: &'a Value, key: &str) -> Option<&'a [Value]> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.len() != 1 {
        return None;
    }
    o.get(key)?.as_array().map(Vec::as_slice)
}

fn str_repr(points: &[u32]) -> Vec<u32> {
    let quote = u32::from('\'');
    let has_single = points.contains(&quote);
    let has_double = points.contains(&u32::from('"'));
    let q = if has_single && !has_double {
        u32::from('"')
    } else {
        quote
    };
    let mut out = vec![q];
    for &c in points {
        match c {
            0x5c => push(&mut out, "\\\\"),
            0x0a => push(&mut out, "\\n"),
            0x0d => push(&mut out, "\\r"),
            0x09 => push(&mut out, "\\t"),
            c if c == q => {
                out.push(u32::from('\\'));
                out.push(q);
            }
            c if c < 0x20 || c == 0x7f => push(&mut out, &format!("\\x{c:02x}")),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}
