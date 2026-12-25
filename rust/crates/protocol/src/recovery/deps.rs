//! `InputDependencies` in encoded form, plus type names for error text.

use std::collections::{BTreeSet, HashMap};

use crate::replay::values::{as_dict, as_list, str_equals};
use openai_responses_proxy_rust_runtime::errors;
use serde_json::Value;

#[derive(Default)]
pub struct InputDependencies {
    pub edges: Vec<(i64, i64)>,
    pub required: BTreeSet<i64>,
}

pub enum Deps {
    Valid(InputDependencies),
    Invalid(String),
}

pub fn attr_error(type_name: &str, attr: &str) -> String {
    errors::labelled(
        errors::MISSING_ATTRIBUTE,
        &format!("'{type_name}' object has no attribute '{attr}'"),
    )
}

impl Deps {
    /// The encoded form of the dependencies instance.
    pub fn to_value(&self) -> Value {
        let Deps::Valid(d) = self else {
            return Value::Null;
        };
        let edges: Vec<Value> = d
            .edges
            .iter()
            .map(|(dependent, call)| serde_json::json!({"$tuple": [dependent, call]}))
            .collect();
        let required: Vec<i64> = d.required.iter().copied().collect();
        serde_json::json!({
            "$object": "InputDependencies",
            "attrs": {
                "edges": edges,
                "required": {"$set": required},
            }
        })
    }
    pub fn required(&self) -> Result<&BTreeSet<i64>, String> {
        match self {
            Deps::Valid(d) => Ok(&d.required),
            Deps::Invalid(name) => Err(attr_error(name, "required")),
        }
    }

    pub fn allows(&self, retained: &BTreeSet<i64>) -> Result<bool, String> {
        match self {
            Deps::Valid(d) => Ok(d.required.is_subset(retained)
                && d.edges.iter().all(|(dependent, call)| {
                    !retained.contains(dependent) || retained.contains(call)
                })),
            Deps::Invalid(name) => Err(attr_error(name, "allows")),
        }
    }

    /// `InputDependencies.retain`: advance provenance after an accepted recovery.
    pub fn retain(&mut self, indices: &[i64]) {
        let Deps::Valid(d) = self else {
            return;
        };
        let positions: HashMap<i64, i64> = indices
            .iter()
            .enumerate()
            .map(|(selected, &original)| (original, selected as i64))
            .collect();
        d.edges = d
            .edges
            .iter()
            .filter_map(|&(dependent, call)| {
                let &new_dependent = positions.get(&dependent)?;
                let &new_call = positions.get(&call)?;
                Some((new_dependent, new_call))
            })
            .collect();
        d.required = d
            .required
            .iter()
            .filter_map(|index| positions.get(index).copied())
            .collect();
    }
}

/// Resolve the caller's dependencies, falling back to the projection's own.
pub fn resolve(input_dependencies: Option<Value>, portable: &Value) -> Deps {
    match input_dependencies {
        Some(value) => parse(&value),
        None => parse(portable),
    }
}

pub fn parse(value: &Value) -> Deps {
    let Value::Object(o) = value else {
        return Deps::Invalid(type_name(value));
    };
    if o.len() == 2
        && let (Some(object), Some(attrs)) = (o.get("$object"), o.get("attrs"))
        && let Some(name) = instance_name(object)
    {
        if name == "InputDependencies"
            && let Some(deps) = parse_fields(attrs)
        {
            return Deps::Valid(deps);
        }
        return Deps::Invalid(name);
    }
    Deps::Invalid(type_name(value))
}

fn instance_name(value: &Value) -> Option<String> {
    match value {
        Value::String(name) => Some(name.clone()),
        Value::Object(o) => o.get("name")?.as_str().map(str::to_string),
        _ => None,
    }
}

fn parse_fields(attrs: &Value) -> Option<InputDependencies> {
    let dict = as_dict(attrs)?;
    let mut deps = InputDependencies::default();
    if let Some(edges) = dict.get("edges") {
        let items = as_list(edges)?;
        for item in items {
            let pair = match item {
                Value::Object(o) if o.len() == 1 => o.get("$tuple")?.as_array()?,
                Value::Array(items) => items,
                _ => return None,
            };
            let [dependent, call] = pair.as_slice() else {
                return None;
            };
            deps.edges.push((int_value(dependent)?, int_value(call)?));
        }
    }
    if let Some(required) = dict.get("required") {
        let Value::Object(o) = required else {
            return None;
        };
        let items = o.get("$set")?.as_array()?;
        for item in items {
            deps.required.insert(int_value(item)?);
        }
    }
    Some(deps)
}

fn int_value(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) if !n.is_f64() => n.as_i64(),
        Value::Object(o) if o.len() == 1 => o.get("$int")?.as_str()?.parse().ok(),
        _ => None,
    }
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
        Value::Object(o) => {
            if o.len() == 1
                && let Some((key, inner)) = o.iter().next()
            {
                return match key.as_str() {
                    "$int" => "int",
                    "$num" | "$float" => "float",
                    "$utf16" | "$codepoints" => "str",
                    "$tuple" => "tuple",
                    "$set" => "set",
                    "$bytes" => "bytes",
                    "$dict" => "dict",
                    "$object" => match inner {
                        Value::Object(_) => "dict",
                        Value::String(name) => name.as_str(),
                        _ => "object",
                    },
                    "$repr" => "object",
                    _ => "dict",
                }
                .to_string();
            }
            if o.len() == 2
                && let Some(object) = o.get("$object")
                && o.contains_key("attrs")
            {
                return instance_name(object).unwrap_or_else(|| "object".to_string());
            }
            "dict".to_string()
        }
    }
}

/// `value` is an encoded string equal to `text`.
pub fn str_is(value: Option<&Value>, text: &str) -> bool {
    value.is_some_and(|v| str_equals(v, text))
}
