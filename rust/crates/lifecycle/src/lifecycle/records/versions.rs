//! Installed release version helpers, ported from `records.py`.

use serde_json::{Value, json};

use super::super::py;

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

/// Port of `compare_versions` (`records.py:294`).
pub fn compare_versions(left: &str, right: &str) -> Result<i64, String> {
    let Some(left_parts) = version_segments(left) else {
        return Err(py::install_error(
            "installed release state version is invalid",
        ));
    };
    let Some(right_parts) = version_segments(right) else {
        return Err(py::install_error(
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

/// Port of `is_version` (`records.py:300`).
pub fn is_version(value: &Value) -> Result<Value, String> {
    Ok(Value::Bool(
        matches!(value, Value::String(text) if is_version_text(text)),
    ))
}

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

fn py_int(text: &str) -> Value {
    let trimmed = text.trim_start_matches('0');
    let digits = if trimmed.is_empty() { "0" } else { trimmed };
    if let Ok(value) = digits.parse::<i64>()
        && (-9_007_199_254_740_992..=9_007_199_254_740_992).contains(&value)
    {
        return json!(value);
    }
    json!({"$int": digits})
}

/// Port of `version_key` (`records.py:305`).
pub fn version_key(value: &str) -> Result<Value, String> {
    let Some(parts) = version_segments(value) else {
        return Err(py::install_error(
            "installed release state version is invalid",
        ));
    };
    Ok(json!({"$tuple": [
        py_int(&parts[0]),
        py_int(&parts[1]),
        py_int(&parts[2])
    ]}))
}
