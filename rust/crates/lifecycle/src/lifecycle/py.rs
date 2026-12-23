//! Python value, path, and error semantics shared by the lifecycle modules.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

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

pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Object(map) => {
            if map.len() == 1
                && let Some((key, _)) = map.iter().next()
            {
                return match key.as_str() {
                    "$tuple" => "tuple",
                    "$set" => "set",
                    "$bytes" => "bytes",
                    "$dict" => "dict",
                    "$path" => "PosixPath",
                    "$int" => "int",
                    "$float" | "$num" => "float",
                    _ => "dict",
                };
            }
            "dict"
        }
        _ => identity::type_name(value),
    }
}

/// The Python dict a value stands for, or `None` when it is another Python type.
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

pub fn attribute_error(value: &Value, attribute: &str) -> String {
    format!(
        "AttributeError: '{}' object has no attribute '{attribute}'",
        type_name(value)
    )
}

pub fn dict_get(value: &Value, key: &str) -> Result<Option<Value>, String> {
    let Some(map) = dict_view(value) else {
        return Err(attribute_error(value, "get"));
    };
    Ok(map.get(key).cloned())
}

pub fn dict_get_or_null(value: &Value, key: &str) -> Result<Value, String> {
    Ok(dict_get(value, key)?.unwrap_or(Value::Null))
}

pub fn py_eq(left: &Value, right: &Value) -> bool {
    identity::py_eq(left, right)
}

pub fn install_error(message: impl Into<String>) -> String {
    format!(
        "openai_responses_proxy_rust.errors.InstallError: {}",
        message.into()
    )
}

pub fn install_error_with_class(class: &str, message: impl AsRef<str>) -> String {
    format!(
        "openai_responses_proxy_rust.errors.{class}: {}",
        message.as_ref()
    )
}

pub fn fs_path(path: &Path) -> &Path {
    if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    }
}

/// `str(Path(value))`: collapses duplicate slashes and `.` segments, drops a trailing slash.
pub fn py_path_string(path: &Path) -> String {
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

/// `os.path.abspath` without resolving links.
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

/// `os.path.realpath(os.path.abspath(path))`.
pub fn realpath(path: &Path) -> PathBuf {
    let absolute = abspath(path);
    std::fs::canonicalize(&absolute).unwrap_or(absolute)
}

/// A lowercase 32-hex-digit identifier for a temporary file name.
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

pub fn python_str(value: &Value) -> String {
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
                    other => python_str(other),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(_) => "{...}".to_string(),
    }
}
