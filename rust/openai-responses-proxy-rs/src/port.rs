//! The Rust port of `src/openai_responses_proxy/` (`product_identity`, `errors`, `json_value`).
//!
//! The bridge hands Python values across as `serde_json::Value`, so Python objects arrive as
//! `{"$object": "<class>", "attrs": {...}}` and the recording markers described in
//! `rust-anything explain values`. Errors keep the original's class and message text.

use serde_json::{Map, Value};

const DISPLAY_NAME: &str = "OpenAI Responses Proxy";
const ENVIRONMENT_PREFIX: &str = "OPENAI_RESPONSES_PROXY";
const RELEASE_PLATFORMS: &[&str] = &["linux-x86_64", "macos-arm64"];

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
fn marker(o: &Map<String, Value>) -> Option<(&str, &Value)> {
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

/// Port of `environment_name` (`product_identity.py:23`).
pub fn environment_name(suffix: String) -> Result<String, String> {
    Ok(format!("{ENVIRONMENT_PREFIX}_{suffix}"))
}

/// Port of `native_release_platform` (`product_identity.py:28`).
pub fn native_release_platform(system: String, machine: String) -> Result<String, String> {
    let platform_id = match (system.as_str(), machine.as_str()) {
        ("Darwin", "arm64") => "macos-arm64",
        ("Linux", "x86_64") => "linux-x86_64",
        _ => {
            return Err(format!(
                "ValueError: unsupported native release platform: {system}-{machine}"
            ));
        }
    };
    if !RELEASE_PLATFORMS.contains(&platform_id) {
        return Err(
            "ValueError: native release platform is absent from the release inventory".to_string(),
        );
    }
    Ok(platform_id.to_string())
}

/// Port of `release_title` (`product_identity.py:40`).
pub fn release_title(tag: String) -> Result<String, String> {
    Ok(format!("{DISPLAY_NAME} {tag}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn environment_names_keep_the_suffix_verbatim() {
        assert_eq!(
            environment_name("HOME".into()).unwrap(),
            "OPENAI_RESPONSES_PROXY_HOME"
        );
        assert_eq!(
            environment_name("Hello World".into()).unwrap(),
            "OPENAI_RESPONSES_PROXY_Hello World"
        );
    }

    #[test]
    fn native_release_platform_accepts_only_the_released_hosts() {
        assert_eq!(
            native_release_platform("Darwin".into(), "arm64".into()).unwrap(),
            "macos-arm64"
        );
        assert_eq!(
            native_release_platform("Linux".into(), "x86_64".into()).unwrap(),
            "linux-x86_64"
        );
        assert_eq!(
            native_release_platform("Windows".into(), "AMD64".into()).unwrap_err(),
            "ValueError: unsupported native release platform: Windows-AMD64"
        );
    }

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
