//! Installed release version helpers.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Value, json};

use super::super::encoded;

fn version_segments(value: &str) -> Option<Vec<String>> {
    if !is_version_text(value) {
        return None;
    }
    Some(
        value
            .split('.')
            .map(|part| part.trim_start_matches('0').to_string())
            .map(|part| {
                if part.is_empty() {
                    "0".to_string()
                } else {
                    part
                }
            })
            .collect(),
    )
}

fn compare_digit_strings(left: &str, right: &str) -> std::cmp::Ordering {
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

/// Compare two `major.minor.patch` versions, returning -1, 0 or 1; invalid versions are refused.
pub fn compare_versions(left: &str, right: &str) -> errors::Result<i64> {
    let Some(left_parts) = version_segments(left) else {
        return Err(encoded::install_error(
            "installed release state version is invalid",
        ));
    };
    let Some(right_parts) = version_segments(right) else {
        return Err(encoded::install_error(
            "installed release state version is invalid",
        ));
    };
    let mut ordering = std::cmp::Ordering::Equal;
    for (left_part, right_part) in left_parts.iter().zip(&right_parts) {
        ordering = compare_digit_strings(left_part, right_part);
        if ordering != std::cmp::Ordering::Equal {
            break;
        }
    }
    Ok(match ordering {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
    })
}

/// Whether a JSON value is a version string, as an encoded boolean.
pub fn is_version(value: &Value) -> errors::Result<Value> {
    Ok(Value::Bool(
        matches!(value, Value::String(text) if is_version_text(text)),
    ))
}

/// Whether `text` is a `major.minor.patch` version without leading zeros.
#[must_use]
pub fn is_version_text(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts.iter().all(|part| {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && (part == &"0" || !part.starts_with('0'))
    })
}

fn int_value(text: &str) -> Value {
    let trimmed = text.trim_start_matches('0');
    let digits = if trimmed.is_empty() { "0" } else { trimmed };
    if let Ok(value) = digits.parse::<i64>()
        && (-9_007_199_254_740_992..=9_007_199_254_740_992).contains(&value)
    {
        return json!(value);
    }
    json!({"$int": digits})
}

/// A `$tuple` key of the three numeric version segments for ordering.
pub fn version_key(value: &str) -> errors::Result<Value> {
    let Some(parts) = version_segments(value) else {
        return Err(encoded::install_error(
            "installed release state version is invalid",
        ));
    };
    Ok(
        openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![
            int_value(&parts[0]),
            int_value(&parts[1]),
            int_value(&parts[2]),
        ]),
    )
}
