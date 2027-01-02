//! Encoded value, path, and error semantics shared by the lifecycle modules.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use openai_responses_proxy_rust_runtime::errors;
pub use openai_responses_proxy_rust_runtime::json_value::type_name;
use openai_responses_proxy_rust_serving::serving::identity;

const MARKERS: [&str; 24] = [
    "$bytes",
    "$codepoints",
    "$complex",
    "$cycle",
    "$date",
    "$datetime",
    "$decimal",
    "$dict",
    "$float",
    "$fraction",
    "$int",
    "$num",
    "$numpy",
    "$object",
    "$path",
    "$range",
    "$repr",
    "$set",
    "$time",
    "$timedelta",
    "$tuple",
    "$undefined",
    "$utf16",
    "$uuid",
];

/// The dict a value stands for, or `None` when it is another encoded type.
#[must_use]
pub fn dict_view(value: &Value) -> Option<&Map<String, Value>> {
    let Value::Object(map) = value else {
        return None;
    };
    if map.len() == 1 {
        if let Some(Value::Object(inner)) = map.get("$object") {
            return Some(inner);
        }
        if let Some((key, _)) = map.iter().next()
            && MARKERS.contains(&key.as_str())
        {
            return None;
        }
    }
    Some(map)
}

/// A `MissingAttributeError` naming the value type and attribute.
#[must_use]
pub fn attribute_error(value: &Value, attribute: &str) -> errors::ProductError {
    errors::labelled(
        errors::MISSING_ATTRIBUTE,
        &format!(
            "value of type '{}' has no attribute '{attribute}'",
            type_name(value)
        ),
    )
}

/// Look up `key` in an encoded dict, or fail when the value is not a dict.
pub fn dict_get(value: &Value, key: &str) -> errors::Result<Option<Value>> {
    let Some(map) = dict_view(value) else {
        return Err(attribute_error(value, "get"));
    };
    Ok(map.get(key).cloned())
}

/// Look up `key` in an encoded dict, returning null when absent.
pub fn dict_get_or_null(value: &Value, key: &str) -> errors::Result<Value> {
    Ok(dict_get(value, key)?.unwrap_or(Value::Null))
}

/// Product value equality.
#[must_use]
pub fn value_eq(left: &Value, right: &Value) -> bool {
    identity::value_eq(left, right)
}

/// An `InstallError` with `message`.
pub fn install_error(message: impl Into<String>) -> errors::ProductError {
    let message = message.into();
    errors::labelled(errors::INSTALL, &message)
}

/// Treat an empty path as `.` for filesystem calls.
#[must_use]
pub fn fs_path(path: &Path) -> &Path {
    if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    }
}

/// Normalize a path string: collapse repeated slashes (keeping a leading `//`) and `.` segments, and drop a trailing slash.
#[must_use]
pub fn path_string(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.is_empty() {
        return ".".to_string();
    }
    let absolute = text.starts_with('/');
    let double_leading = text.starts_with("//") && !text.starts_with("///");
    let mut parts = Vec::new();
    for part in text.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        parts.push(part);
    }
    if absolute {
        if double_leading {
            format!("//{}", parts.join("/"))
        } else if parts.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", parts.join("/"))
        }
    } else if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Make a path absolute and normalize `.` and `..` without resolving symlinks.
#[must_use]
pub fn abspath(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let joined = if text.starts_with('/') {
        text.into_owned()
    } else {
        let cwd = std::env::current_dir()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".to_string());
        if text.is_empty() {
            cwd
        } else {
            format!("{cwd}/{text}")
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    PathBuf::from(format!("/{}", parts.join("/")))
}

/// Resolve a path to its absolute canonical target, following symlinks when possible.
#[must_use]
pub fn realpath(path: &Path) -> PathBuf {
    let absolute = abspath(path);
    std::fs::canonicalize(&absolute).unwrap_or(absolute)
}

/// A lowercase 32-hex-digit identifier for a temporary file name.
#[must_use]
pub fn uuid_hex32() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom")
        && file.read_exact(&mut bytes).is_ok()
    {
        return bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    format!("{:032x}", nanos ^ (pid << 64))
}

/// The text form of an encoded value (booleans as `True`/`False`, null as `None`).
#[must_use]
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(|item| match item {
                    Value::String(text) => format!("'{text}'"),
                    other => value_text(other),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(_) => "{...}".to_string(),
    }
}
