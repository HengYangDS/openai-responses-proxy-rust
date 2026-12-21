//! Product error descriptions, ported from `errors.py`.
//!
//! Python exceptions arrive as `{"$object": "<class>", "attrs": {...}}` values; the class names
//! and message text stay those of the original.

use serde_json::{Map, Value};

const PRODUCT_ERROR_CLASSES: &[&str] = &[
    "ProductError",
    "UnsupportedPlatformError",
    "InstallError",
    "InstallInputError",
    "NotInstalledError",
    "RecoveryRequiredError",
    "RecoveryStateError",
    "RollbackStateError",
    "ProductAssemblyError",
    "NativeServiceUnavailableError",
];

const OS_ERROR_CLASSES: &[&str] = &[
    "OSError",
    "BlockingIOError",
    "ChildProcessError",
    "ConnectionError",
    "BrokenPipeError",
    "ConnectionAbortedError",
    "ConnectionRefusedError",
    "ConnectionResetError",
    "FileExistsError",
    "FileNotFoundError",
    "InterruptedError",
    "IsADirectoryError",
    "NotADirectoryError",
    "PermissionError",
    "ProcessLookupError",
    "TimeoutError",
];

/// Python `type(value).__name__` for a value the bridge encodes.
fn python_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) => {
            if n.is_f64() {
                "float"
            } else {
                "int"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(o) => match o.get("$object") {
            Some(Value::String(name)) if o.contains_key("attrs") => {
                // The class names that reach this bridge are fixed; unknown classes are rare.
                match name.as_str() {
                    "OSError" => "OSError",
                    _ => "object",
                }
            }
            Some(Value::Object(_)) => "dict",
            _ => match marker(o) {
                Some(("$tuple", _)) => "tuple",
                Some(("$set", _)) => "set",
                Some(("$bytes", _)) => "bytes",
                Some(("$path", _)) => "PosixPath",
                Some(("$num", _)) | Some(("$float", _)) => "float",
                Some(("$int", _)) => "int",
                Some(("$utf16", _)) | Some(("$codepoints", _)) => "str",
                Some(("$dict", _)) => "dict",
                _ => "dict",
            },
        },
    }
}

/// The lone key of a one-entry marker object, if it is one.
pub(super) fn marker(o: &Map<String, Value>) -> Option<(&str, &Value)> {
    if o.len() == 1 {
        let (key, inner) = o.iter().next()?;
        if key.starts_with('$') {
            return Some((key.as_str(), inner));
        }
    }
    None
}

/// The `errno` attribute read from an encoded Python object.
fn errno_of(error: &Value) -> Result<Option<Value>, String> {
    if let Value::Object(o) = error
        && let (Some(Value::String(class)), Some(Value::Object(attrs))) =
            (o.get("$object"), o.get("attrs"))
    {
        if let Some(errno) = attrs.get("errno") {
            return Ok(Some(errno.clone()));
        }
        if OS_ERROR_CLASSES.contains(&class.as_str()) {
            return Ok(None);
        }
        return Err(format!(
            "AttributeError: '{class}' object has no attribute 'errno'"
        ));
    }
    Err(format!(
        "AttributeError: '{}' object has no attribute 'errno'",
        python_type_name(error)
    ))
}

fn is_python_int(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) if !n.is_f64() => Some(n.to_string()),
        Value::Object(o) => match marker(o) {
            Some(("$int", Value::String(digits))) => Some(digits.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Port of `os_error_detail` (`errors.py:19`).
pub fn os_error_detail(error: Value) -> Result<String, String> {
    let errno = errno_of(&error)?;
    Ok(match errno.as_ref().and_then(is_python_int) {
        Some(code) => format!(" (OS error {code})"),
        None => String::new(),
    })
}

/// Port of `failure_summary` (`errors.py:25`).
pub fn failure_summary(error: Value) -> Result<String, String> {
    if let Value::Object(o) = &error
        && let (Some(Value::String(class)), Some(Value::Object(attrs))) =
            (o.get("$object"), o.get("attrs"))
    {
        if PRODUCT_ERROR_CLASSES.contains(&class.as_str())
            && let Some(Value::String(message)) = attrs.get("message")
        {
            return Ok(message.clone());
        }
        if OS_ERROR_CLASSES.contains(&class.as_str()) {
            let detail = errno_of(&error)?
                .as_ref()
                .and_then(is_python_int)
                .map(|code| format!(" (OS error {code})"))
                .unwrap_or_default();
            return Ok(format!("operating-system operation failed{detail}"));
        }
    }
    Ok("operation failed".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn os_error_detail_reads_only_an_int_errno() {
        assert_eq!(
            os_error_detail(json!({"$object": "OSError", "attrs": {"errno": 13}})).unwrap(),
            " (OS error 13)"
        );
        assert_eq!(
            os_error_detail(json!({"$object": "OSError", "attrs": {"errno": "13"}})).unwrap(),
            ""
        );
        assert_eq!(
            os_error_detail(json!({})).unwrap_err(),
            "AttributeError: 'dict' object has no attribute 'errno'"
        );
    }

    #[test]
    fn failure_summary_bounds_the_cause() {
        assert_eq!(
            failure_summary(json!({"$object": "OSError", "attrs": {"errno": 13}})).unwrap(),
            "operating-system operation failed (OS error 13)"
        );
        assert_eq!(
            failure_summary(json!({"$object": "OSError", "attrs": {}})).unwrap(),
            "operating-system operation failed"
        );
        assert_eq!(
            failure_summary(json!("detail")).unwrap(),
            "operation failed"
        );
    }
}
