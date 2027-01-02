//! Single owner for native installed-runtime identity.

use serde_json::Value;

use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::identity as product_identity;
use openai_responses_proxy_rust_runtime::json_value::type_name;

use super::digest;

/// The payload manifest file name.
pub const MANIFEST_FILENAME: &str = "payload-manifest.json"; // protocol filename owned by serving inventory, imported by lifecycle
/// The supported payload manifest schema version.
pub const MANIFEST_SCHEMA_VERSION: i64 = 3;
/// The release asset receipt file name.
pub const RELEASE_RECEIPT_FILENAME: &str = "release-asset-receipt.json";
/// The installed release state file name.
pub const INSTALLED_RELEASE_STATE_FILENAME: &str = "release-install-state.json";
/// The installed runtime configuration file name.
pub const RUNTIME_CONFIG_FILENAME: &str = "runtime-config.json"; // protocol filename owned by serving inventory, imported by lifecycle
/// The executable member below the native bundle prefix.
#[must_use]
pub fn executable() -> String {
    format!("bin/{}", product_identity::COMMAND_NAME)
}

/// Whether a relative path is a runtime file under `bin/` without empty, `.` or `..` segments or backslashes.
#[must_use]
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

/// The installed executable path under `root`.
#[must_use]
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

fn inventory_error() -> errors::ProductError {
    digest::payload_digest_error("serving payload files do not match the declared inventory")
}

fn runtime_paths(value: &Value) -> errors::Result<Vec<String>> {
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
                    return Err(errors::labelled(
                        errors::MISSING_ATTRIBUTE,
                        &format!(
                            "value of type '{}' has no attribute 'partition'",
                            type_name(item)
                        ),
                    ));
                }
            }
            Ok(paths)
        }
        Value::String(_) => Err(inventory_error()),
        other => Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!("value of type '{}' is not iterable", type_name(other)),
        )),
    }
}

/// Validate that the digest map covers only runtime files and includes the executable, then return the aggregate digest.
pub fn validated_serving_payload_sha256(file_digests: Value) -> errors::Result<String> {
    let paths = runtime_paths(&file_digests)?;
    let executable = executable();
    if !paths.contains(&executable) || paths.iter().any(|path| !is_runtime_file(path)) {
        return Err(inventory_error());
    }
    if !matches!(file_digests, Value::Object(_)) {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "expected a mapping of file digests, got a value of type '{}'",
                type_name(&file_digests)
            ),
        ));
    }
    digest::aggregate_file_digests_sha256(file_digests)
}
