//! Single owner for native installed-runtime identity, ported from `serving/inventory.py`.

use serde_json::Value;

use openai_responses_proxy_rust_runtime::identity as product_identity;

use super::digest;

pub const MANIFEST_FILENAME: &str = "payload-manifest.json"; // recorded-literal: protocol filename owned by serving inventory, imported by lifecycle
pub const MANIFEST_SCHEMA_VERSION: i64 = 3;
pub const RELEASE_RECEIPT_FILENAME: &str = "release-asset-receipt.json";
pub const INSTALLED_RELEASE_STATE_FILENAME: &str = "release-install-state.json";
pub const RUNTIME_CONFIG_FILENAME: &str = "runtime-config.json"; // recorded-literal: protocol filename owned by serving inventory, imported by lifecycle
/// The executable member below the native bundle prefix.
pub fn executable() -> String {
    format!("bin/{}", product_identity::COMMAND_NAME)
}

/// Port of `is_runtime_file` (`serving/inventory.py:27`).
pub fn is_runtime_file(relative: &str) -> bool {
    let Some((prefix, member)) = relative.split_once('/') else {
        return false;
    };
    prefix == "bin"
        && !member.is_empty()
        && member
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\\'))
}

/// Port of `installed_executable` (`serving/inventory.py:37`).
pub fn installed_executable(root: &str) -> String {
    let executable = executable();
    if root.is_empty() {
        executable
    } else if root.ends_with('/') {
        format!("{root}{executable}")
    } else {
        format!("{root}/{executable}")
    }
}

fn type_name(value: &Value) -> &'static str {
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
        Value::Object(_) => "dict",
    }
}

fn inventory_error() -> String {
    digest::payload_digest_error("serving payload files do not match the declared inventory")
}

fn runtime_paths(value: &Value) -> Result<Vec<String>, String> {
    match value {
        Value::Object(_) => Ok(digest::object_view(value)
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()),
        Value::Array(items) => {
            let executable = executable();
            let mut paths = Vec::with_capacity(items.len());
            let mut required = false;
            for item in items {
                if let Value::String(text) = item {
                    if *text == executable {
                        required = true;
                    }
                    paths.push(text.clone());
                }
            }
            if !required {
                return Err(inventory_error());
            }
            for item in items {
                if !matches!(item, Value::String(_)) {
                    return Err(format!(
                        "AttributeError: '{}' object has no attribute 'partition'",
                        type_name(item)
                    ));
                }
            }
            Ok(paths)
        }
        Value::String(_) => Err(inventory_error()),
        other => Err(format!(
            "TypeError: '{}' object is not iterable",
            type_name(other)
        )),
    }
}

/// Port of `validated_serving_payload_sha256` (`serving/inventory.py:42`).
pub fn validated_serving_payload_sha256(file_digests: Value) -> Result<String, String> {
    let paths = runtime_paths(&file_digests)?;
    let executable = executable();
    if !paths.contains(&executable) || paths.iter().any(|path| !is_runtime_file(path)) {
        return Err(inventory_error());
    }
    if !matches!(file_digests, Value::Object(_)) {
        return Err("TypeError: list indices must be integers or slices, not str".to_string());
    }
    digest::aggregate_file_digests_sha256(file_digests)
}
