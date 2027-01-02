//! Installed payload manifest, integrity, and purge ownership.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_protocol::protocol::encode::float_repr;
use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_serving::serving::digest;
use openai_responses_proxy_rust_serving::serving::inventory;

use super::context::RuntimeContext;
use super::encoded;
use super::owned_files;

mod purge;
pub use self::purge::purge_owned_files;

/// The runtime configuration file name.
pub const FILENAME: &str = inventory::RUNTIME_CONFIG_FILENAME;

/// The payload manifest path for a runtime context.
#[must_use]
pub fn payload_manifest_path(ctx: &RuntimeContext) -> PathBuf {
    PathBuf::from(ctx.payload_dir()).join(inventory::MANIFEST_FILENAME)
}

/// Validate file digests and return the aggregate serving payload digest.
pub fn manifest_serving_payload_sha256(file_digests: &Value) -> errors::Result<String> {
    match serving_payload_sha256(file_digests) {
        Ok(value) => Ok(value),
        Err(ProjectionError::Install(message)) => Err(encoded::install_error(message)),
        Err(ProjectionError::Other(message)) => Err(message),
    }
}

enum ProjectionError {
    Install(String),
    Other(errors::ProductError),
}

fn serving_payload_sha256(file_digests: &Value) -> Result<String, ProjectionError> {
    match inventory::validated_serving_payload_sha256(file_digests.clone()) {
        Ok(value) => Ok(value),
        Err(error) => {
            if let Some(message) = error.message_of(errors::PAYLOAD_DIGEST) {
                Err(ProjectionError::Install(message.to_string()))
            } else {
                Err(ProjectionError::Other(error))
            }
        }
    }
}

fn dict_copy(value: &Value) -> errors::Result<Map<String, Value>> {
    if let Some(map) = encoded::dict_view(value) {
        return Ok(map.clone());
    }
    match value {
        Value::String(text) => {
            let length = text.chars().count();
            if length == 0 {
                Ok(Map::new())
            } else {
                Err(errors::labelled(
                    errors::INVALID_VALUE,
                    &format!("mapping entry #0 has length {length}; expected 2"),
                ))
            }
        }
        Value::Array(items) => {
            let mut map = Map::new();
            for (index, item) in items.iter().enumerate() {
                match item {
                    Value::String(text) => {
                        let length = text.chars().count();
                        return Err(errors::labelled(
                            errors::INVALID_VALUE,
                            &format!("mapping entry #{index} has length {length}; expected 2"),
                        ));
                    }
                    Value::Array(pair) if pair.len() == 2 => {
                        if let Value::String(key) = &pair[0] {
                            map.insert(key.clone(), pair[1].clone());
                        } else {
                            return Err(errors::labelled(
                                errors::INVALID_TYPE,
                                &format!(
                                    "value of type '{}' cannot be used as a mapping key",
                                    encoded::type_name(&pair[0])
                                ),
                            ));
                        }
                    }
                    other => {
                        return Err(errors::labelled(
                            errors::INVALID_TYPE,
                            &format!(
                                "mapping entry #{index} is not a sequence (got {})",
                                encoded::type_name(other)
                            ),
                        ));
                    }
                }
            }
            Ok(map)
        }
        other => Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "value of type '{}' is not iterable",
                encoded::type_name(other)
            ),
        )),
    }
}

/// Build the payload manifest value for `version`, serving file digests and receipt digest.
pub fn manifest_for_digests(
    version: &str,
    file_digests: &Value,
    receipt_sha256: &str,
) -> errors::Result<Value> {
    let serving_files = dict_copy(file_digests)?;
    let serving_value = Value::Object(serving_files.clone());
    let aggregate = match serving_payload_sha256(&serving_value) {
        Ok(value) => value,
        Err(ProjectionError::Install(message)) => {
            return Err(encoded::install_error(message));
        }
        Err(ProjectionError::Other(message)) => return Err(message),
    };
    let mut manifest = Map::new();
    manifest.insert(
        "schema_version".to_string(),
        json!(inventory::MANIFEST_SCHEMA_VERSION),
    );
    manifest.insert("release".to_string(), json!(version));
    manifest.insert("files".to_string(), Value::Object(serving_files.clone()));
    manifest.insert("serving_files".to_string(), Value::Object(serving_files));
    manifest.insert(
        "serving_payload_sha256".to_string(),
        Value::String(aggregate),
    );
    manifest.insert(
        "release_receipt_sha256".to_string(),
        Value::String(receipt_sha256.to_string()),
    );
    Ok(Value::Object(manifest))
}

fn escape_json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let value = code - 0x10000;
                    let high = 0xd800 + (value >> 10);
                    let low = 0xdc00 + (value & 0x3ff);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
                }
            }
        }
    }
    out.push('"');
    out
}

fn dump_value(value: &Value, indent: usize, out: &mut String) {
    let padding = " ".repeat(indent);
    let inner_padding = " ".repeat(indent + 2);
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            if number.is_f64() {
                out.push_str(&float_repr(number.as_f64().unwrap_or(0.0)));
            } else {
                out.push_str(&number.to_string());
            }
        }
        Value::String(text) => out.push_str(&escape_json_string(text)),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                out.push_str(&inner_padding);
                dump_value(item, indent + 2, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&padding);
            out.push(']');
        }
        Value::Object(map) => {
            if map.len() == 1
                && let Some(Value::Object(inner)) = map.get("$object")
            {
                dump_value(&Value::Object(inner.clone()), indent, out);
                return;
            }
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str("{\n");
            for (index, key) in keys.iter().enumerate() {
                let item = map.get(*key).unwrap_or(&Value::Null);
                out.push_str(&inner_padding);
                out.push_str(&escape_json_string(key));
                out.push_str(": ");
                dump_value(item, indent + 2, out);
                if index + 1 < keys.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&padding);
            out.push('}');
        }
    }
}

/// Serialize the manifest as pretty-printed JSON with two-space indentation and a trailing newline.
pub fn manifest_bytes(manifest: &Value) -> errors::Result<Vec<u8>> {
    let mut out = String::new();
    dump_value(manifest, 0, &mut out);
    out.push('\n');
    Ok(out.into_bytes())
}

/// Verify the installed payload manifest and files, returning a `$tuple` of `(ok, detail)`.
pub fn verify_payload_manifest(ctx: &RuntimeContext) -> errors::Result<Value> {
    let manifest_path = payload_manifest_path(ctx);
    let content = match std::fs::read_to_string(encoded::fs_path(&manifest_path)) {
        Ok(value) => value,
        Err(_) => {
            return Ok(json!({"$tuple": [false, "installed payload manifest is unavailable"]}));
        }
    };
    let manifest: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(_) => {
            return Ok(json!({"$tuple": [false, "installed payload manifest is unavailable"]}));
        }
    };
    let Some(map) = encoded::dict_view(&manifest) else {
        return Ok(json!({"$tuple": [false, "manifest schema is unsupported"]}));
    };
    let schema = map.get("schema_version").cloned().unwrap_or(Value::Null);
    if !encoded::value_eq(&schema, &json!(inventory::MANIFEST_SCHEMA_VERSION)) {
        return Ok(json!({"$tuple": [false, "manifest schema is unsupported"]}));
    }
    let release = map.get("release").cloned().unwrap_or(Value::Null);
    let files = map.get("files").cloned().unwrap_or(Value::Null);
    let serving_files = map.get("serving_files").cloned().unwrap_or(Value::Null);
    let aggregate = map
        .get("serving_payload_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    let receipt_digest = map
        .get("release_receipt_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    let files_map = encoded::dict_view(&files);
    let serving_map = encoded::dict_view(&serving_files);
    if !matches!(release, Value::String(ref text) if !text.is_empty())
        || files_map.is_none_or(Map::is_empty)
        || serving_map.is_none_or(Map::is_empty)
        || !matches!(aggregate, Value::String(_))
        || !matches!(receipt_digest, Value::String(_))
    {
        return Ok(json!({"$tuple": [false, "manifest is incomplete"]}));
    }
    let Some(files_map) = files_map else {
        return Ok(json!({"$tuple": [false, "manifest is incomplete"]}));
    };
    let Some(serving_map) = serving_map else {
        return Ok(json!({"$tuple": [false, "manifest is incomplete"]}));
    };
    let declared = match owned_files::declared_files(&manifest) {
        Ok(value) => value,
        Err(error) => {
            let message = error
                .message_of(errors::INSTALL)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Ok(json!({"$tuple": [false, message]}));
        }
    };
    let mut expected_files: Vec<String> = declared
        .get("$set")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    expected_files.sort();
    let required = inventory::executable();
    if !expected_files.iter().any(|name| name == &required)
        || expected_files
            .iter()
            .any(|name| !inventory::is_runtime_file(name))
    {
        return Ok(json!({"$tuple": [false, "manifest file set mismatch"]}));
    }
    let mut serving_names: Vec<String> = serving_map.keys().cloned().collect();
    serving_names.sort();
    if serving_names != expected_files {
        return Ok(json!({"$tuple": [false, "manifest serving file set mismatch"]}));
    }
    for (relative, expected) in files_map {
        let digest_text = match expected {
            Value::String(text) if text.len() == digest::SHA256_HEX_LENGTH => text,
            _ => {
                return Ok(json!({"$tuple": [false, format!("invalid digest: {relative}")]}));
            }
        };
        let path = owned_files::path(Path::new(&ctx.payload_dir()), relative);
        let actual = match digest::sha256_file(&path) {
            Ok(value) => value,
            Err(_) => {
                return Ok(json!({"$tuple": [
                    false,
                    format!("installed payload file is unavailable: {relative}")
                ]}));
            }
        };
        if &actual != digest_text {
            return Ok(json!({"$tuple": [false, format!("hash mismatch: {relative}")]}));
        }
    }
    for (relative, expected) in serving_map {
        let actual = files_map.get(relative).cloned().unwrap_or(Value::Null);
        if !encoded::value_eq(&actual, expected) {
            return Ok(json!({"$tuple": [
                false,
                format!("serving digest mismatch: {relative}")
            ]}));
        }
    }
    let actual_aggregate = match serving_payload_sha256(&serving_files) {
        Ok(value) => value,
        Err(ProjectionError::Install(message)) => {
            return Ok(json!({"$tuple": [false, message]}));
        }
        Err(ProjectionError::Other(message)) => {
            return Ok(json!({"$tuple": [false, message.to_string()]}));
        }
    };
    if !encoded::value_eq(&aggregate, &Value::String(actual_aggregate)) {
        return Ok(json!({"$tuple": [
            false,
            "serving payload aggregate mismatch"
        ]}));
    }
    let receipt_text = match &receipt_digest {
        Value::String(text) if text.len() == digest::SHA256_HEX_LENGTH => text.clone(),
        _ => {
            return Ok(json!({"$tuple": [false, "release receipt digest is invalid"]}));
        }
    };
    let receipt_path = Path::new(&ctx.payload_dir()).join(inventory::RELEASE_RECEIPT_FILENAME);
    let actual_receipt = match digest::sha256_file(&receipt_path) {
        Ok(value) => value,
        Err(_) => {
            return Ok(json!({"$tuple": [
                false,
                "installed release receipt is unavailable"
            ]}));
        }
    };
    if actual_receipt != receipt_text {
        return Ok(json!({"$tuple": [
            false,
            "release receipt digest mismatch"
        ]}));
    }
    let release_text = release.as_str().unwrap_or("");
    Ok(json!({"$tuple": [
        true,
        format!("release {release_text}; {} files verified", files_map.len())
    ]}))
}

/// The owned payload file digests for the runtime payload directory.
pub fn owned_payload_files(ctx: &RuntimeContext) -> errors::Result<Value> {
    let payload_dir = ctx.payload_dir();
    let install = Path::new(&payload_dir);
    let manifest_path = payload_manifest_path(ctx);
    if std::fs::symlink_metadata(encoded::fs_path(&manifest_path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(encoded::install_error(
            "installed payload manifest is a symlink",
        ));
    }
    if std::fs::symlink_metadata(encoded::fs_path(&manifest_path)).is_err() {
        return Err(encoded::install_error(
            "installed payload manifest is required",
        ));
    }
    let verified = verify_payload_manifest(ctx)?;
    let parts = verified.get("$tuple").and_then(Value::as_array);
    let ok = parts
        .and_then(|items| items.first())
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let detail = parts
        .and_then(|items| items.get(1))
        .and_then(Value::as_str)
        .unwrap_or("");
    if !ok {
        return Err(encoded::install_error(format!(
            "installed payload integrity check failed: {detail}"
        )));
    }
    let inventory_value = owned_files::current_inventory(install)?;
    let mut names: Vec<String> = inventory_value
        .get("$set")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut result = Map::new();
    for relative in names {
        let file = owned_files::regular_file(install, &relative, "installed payload purge")?;
        let digest_value = digest::sha256_file(&file)?;
        result.insert(relative, Value::String(digest_value));
    }
    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_bytes_matches_pretty_json() {
        let value = json!({"unicode": "é", "nested": {"z": 1, "a": 2}});
        let bytes = manifest_bytes(&value).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "{\n  \"nested\": {\n    \"a\": 2,\n    \"z\": 1\n  },\n  \"unicode\": \"\\u00e9\"\n}\n"
        );
    }

    #[test]
    fn serving_payload_sha_converts_digest_errors() {
        let error = manifest_serving_payload_sha256(&json!({})).unwrap_err();
        assert_eq!(
            error,
            "InstallError: serving payload files do not match the declared inventory"
        );
    }
}
