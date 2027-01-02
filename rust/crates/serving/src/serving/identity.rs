//! Freeze the exact loaded serving payload before listener startup.

use std::path::{Path, PathBuf};

use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::json_value::type_name;
use serde_json::{Map, Value};

use super::{digest, inventory};

/// The payload generation selector file name.
pub const PAYLOAD_SELECTOR_FILENAME: &str = "payload-selection.json";
/// The schema version of the payload generation selector.
pub const PAYLOAD_SELECTOR_SCHEMA: i64 = 1;
/// The directory under the install root holding payload generations.
pub const PAYLOAD_GENERATIONS_DIRNAME: &str = "generations";
const PAYLOAD_SELECTOR_FIELDS: [&str; 3] = ["schema_version", "active", "predecessor"];
const RUNTIME_PAYLOAD_FIELDS: [(&str, &str); 4] = [
    ("release", "release"),
    ("serving_payload_sha256", "serving_payload_sha256"),
    ("release_receipt_sha256", "release_receipt_sha256"),
    ("payload_manifest_sha256", "manifest_sha256"),
];

/// The frozen identity of the serving payload loaded at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedPayloadIdentity {
    /// The release version.
    pub release: String,
    /// Aggregate digest of the serving payload files.
    pub serving_payload_sha256: String,
    /// The release receipt digest declared in the manifest; `committed_payload` compares it with the on-disk receipt, `freeze_loaded_payload` does not.
    pub release_receipt_sha256: String,
    /// Digest of the payload manifest.
    pub manifest_sha256: String,
    /// The payload generation root directory.
    pub root: PathBuf,
}

impl LoadedPayloadIdentity {
    /// The payload identity fields reported by the runtime status.
    #[must_use]
    pub fn identity_fields(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("release".to_string(), Value::String(self.release.clone()));
        out.insert(
            "serving_payload_sha256".to_string(),
            Value::String(self.serving_payload_sha256.clone()),
        );
        out.insert(
            "release_receipt_sha256".to_string(),
            Value::String(self.release_receipt_sha256.clone()),
        );
        out.insert(
            "manifest_sha256".to_string(),
            Value::String(self.manifest_sha256.clone()),
        );
        out
    }
}

/// The active payload generation and its predecessor from the selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayloadSelection {
    /// The active generation name.
    pub active: String,
    /// The previous generation name, if any.
    pub predecessor: Option<String>,
}

/// Product value equality: booleans compare as 1 and 0 with numbers, numbers by value, and arrays and objects by entry.
#[must_use]
pub fn value_eq(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Bool(a), Value::Number(b)) | (Value::Number(b), Value::Bool(a)) => {
            let n = if *a { 1.0 } else { 0.0 };
            number_value(b).is_some_and(|x| x == n)
        }
        (Value::Number(a), Value::Number(b)) => number_eq(a, b),
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| value_eq(x, y))
        }
        (Value::Object(_), Value::Object(_)) => {
            let Some(a) = digest::object_view(left) else {
                return false;
            };
            let Some(b) = digest::object_view(right) else {
                return false;
            };
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| value_eq(value, other)))
        }
        _ => false,
    }
}

fn number_value(n: &serde_json::Number) -> Option<f64> {
    n.as_f64()
}

fn number_eq(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    if a.is_f64() || b.is_f64() {
        return a.as_f64() == b.as_f64();
    }
    match (a.as_i64(), b.as_i64()) {
        (Some(x), Some(y)) => x == y,
        _ => a.as_u64() == b.as_u64(),
    }
}

fn dict_get(value: &Value, key: &str) -> errors::Result<Option<Value>> {
    let Some(map) = digest::object_view(value) else {
        return Err(errors::labelled(
            errors::MISSING_ATTRIBUTE,
            &format!(
                "value of type '{}' has no attribute 'get'",
                type_name(value)
            ),
        ));
    };
    Ok(map.get(key).cloned())
}

/// Whether the runtime status identity fields match the expected payload identity.
pub fn runtime_payload_matches(runtime: &Value, expected: &Value) -> errors::Result<bool> {
    for (runtime_field, expected_field) in RUNTIME_PAYLOAD_FIELDS {
        let actual = dict_get(runtime, runtime_field)?.unwrap_or(Value::Null);
        let wanted = dict_get(expected, expected_field)?.unwrap_or(Value::Null);
        if !value_eq(&actual, &wanted) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether `text` is a 32-character lowercase hex generation name.
#[must_use]
pub fn is_payload_generation_name_text(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a JSON string is a valid payload generation name.
#[must_use]
pub fn is_payload_generation_name(value: &Value) -> bool {
    matches!(value, Value::String(text) if is_payload_generation_name_text(text))
}

/// Return the generation name text or refuse with a validation error.
pub fn require_payload_generation_name(value: &Value) -> errors::Result<String> {
    if is_payload_generation_name(value)
        && let Value::String(text) = value
    {
        return Ok(text.clone());
    }
    Err(errors::labelled(
        errors::INVALID_VALUE,
        "payload generation identity is invalid",
    ))
}

type Manifest = Map<String, Value>;

fn read_manifest(path: &Path) -> errors::Result<Manifest> {
    let bytes = std::fs::read(path).map_err(|error| digest::io_error_json(&error, path))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| errors::labelled(errors::ENCODING, "payload manifest is not valid UTF-8"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| errors::labelled(errors::INVALID_JSON, &error.to_string()))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(errors::labelled(
            errors::INVALID_TYPE,
            "payload manifest must be an object",
        )),
    }
}

fn digest_mapping(manifest: &Manifest, field: &str) -> errors::Result<Vec<(String, String)>> {
    let invalid = || {
        errors::labelled(
            errors::INVALID_VALUE,
            &format!("installed manifest {field} mapping is invalid"),
        )
    };
    let Some(Value::Object(map)) = manifest.get(field) else {
        return Err(invalid());
    };
    let mut entries = Vec::with_capacity(map.len());
    for (path, value) in map {
        let Value::String(expected) = value else {
            return Err(invalid());
        };
        entries.push((path.clone(), expected.clone()));
    }
    Ok(entries)
}

fn verify_runtime_files(root: &Path, expected: &[(String, String)]) -> errors::Result<String> {
    let has_executable = expected
        .iter()
        .any(|(path, _)| *path == inventory::executable());
    if !has_executable
        || expected
            .iter()
            .any(|(path, _)| !inventory::is_runtime_file(path))
    {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "installed inventory does not match the executable platform",
        ));
    }
    let aggregate = digest::aggregate_entries(expected)?;
    for (path, value) in expected {
        if digest::sha256_file(&root.join(path))? != *value {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                "installed payload digest mismatch",
            ));
        }
    }
    Ok(aggregate)
}

fn identity(
    root: &Path,
    manifest: &Manifest,
    aggregate: &str,
    require_receipt_file: bool,
) -> errors::Result<LoadedPayloadIdentity> {
    let mismatch = || {
        errors::labelled(
            errors::INVALID_VALUE,
            "installed successor identity mismatch",
        )
    };
    let Some(Value::String(release)) = manifest.get("release") else {
        return Err(mismatch());
    };
    if release.is_empty() {
        return Err(mismatch());
    }
    let aggregate_ok = matches!(
        manifest.get("serving_payload_sha256"),
        Some(Value::String(value)) if value == aggregate
    );
    if !aggregate_ok {
        return Err(mismatch());
    }
    let receipt = manifest.get("release_receipt_sha256");
    if !receipt.is_some_and(digest::is_sha256) {
        return Err(mismatch());
    }
    if require_receipt_file {
        let actual = digest::sha256_file(&root.join(inventory::RELEASE_RECEIPT_FILENAME))?;
        let receipt_ok = matches!(receipt, Some(Value::String(value)) if value == &actual);
        if !receipt_ok {
            return Err(mismatch());
        }
    }
    let manifest_sha256 = digest::sha256_file(&root.join(inventory::MANIFEST_FILENAME))?;
    let Some(Value::String(receipt)) = receipt else {
        return Err(mismatch());
    };
    Ok(LoadedPayloadIdentity {
        release: release.clone(),
        serving_payload_sha256: aggregate.to_string(),
        release_receipt_sha256: receipt.clone(),
        manifest_sha256,
        root: root.to_path_buf(),
    })
}

fn runtime_root(executable: &Path) -> errors::Result<PathBuf> {
    let resolved = executable
        .canonicalize()
        .map_err(|error| digest::io_error_json(&error, executable))?;
    let Some(root) = resolved.parent().and_then(Path::parent) else {
        return Err(errors::labelled(
            errors::INDEX_OUT_OF_RANGE,
            "index out of range",
        ));
    };
    if resolved != root.join(inventory::executable()) {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "executable is outside the installed runtime identity",
        ));
    }
    Ok(root.to_path_buf())
}

/// Freeze the loaded payload identity from the manifest `serving_files` digests; `None` when invalid. It does not check the manifest schema, `files == serving_files` or the on-disk release receipt (see `committed_payload`).
#[must_use]
pub fn freeze_loaded_payload(executable: &Path) -> Option<LoadedPayloadIdentity> {
    let root = runtime_root(executable).ok()?;
    let manifest = read_manifest(&root.join(inventory::MANIFEST_FILENAME)).ok()?;
    let expected = digest_mapping(&manifest, "serving_files").ok()?;
    let aggregate = verify_runtime_files(&root, &expected).ok()?;
    identity(&root, &manifest, &aggregate, false).ok()
}

fn serving_files(manifest: &Manifest) -> errors::Result<Vec<(String, String)>> {
    let schema = manifest
        .get("schema_version")
        .cloned()
        .unwrap_or(Value::Null);
    if !value_eq(&schema, &Value::from(inventory::MANIFEST_SCHEMA_VERSION)) {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "installed manifest schema mismatch",
        ));
    }
    let files = digest_mapping(manifest, "files")?;
    let serving = digest_mapping(manifest, "serving_files")?;
    let same = files.len() == serving.len()
        && files
            .iter()
            .all(|(path, value)| serving.iter().any(|(other, v)| other == path && v == value));
    if !same {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "serving digest mismatch",
        ));
    }
    Ok(files)
}

/// Freeze the identity of a committed payload: requires manifest schema version 3, matching `files` and `serving_files` digests, and an on-disk release receipt hashing to `release_receipt_sha256`; `None` when invalid.
#[must_use]
pub fn committed_payload(executable: &Path) -> Option<LoadedPayloadIdentity> {
    let root = runtime_root(executable).ok()?;
    let manifest = read_manifest(&root.join(inventory::MANIFEST_FILENAME)).ok()?;
    let files = serving_files(&manifest).ok()?;
    let aggregate = verify_runtime_files(&root, &files).ok()?;
    identity(&root, &manifest, &aggregate, true).ok()
}

/// Read and validate the payload generation selector at `selector`.
pub fn read_payload_selection(selector: &Path) -> errors::Result<PayloadSelection> {
    let invalid = || {
        errors::labelled(
            errors::INVALID_VALUE,
            "payload generation selector is invalid",
        )
    };
    let metadata = match std::fs::symlink_metadata(selector) {
        Ok(metadata) => metadata,
        Err(_) => return Err(invalid()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(invalid());
    }
    let content = std::fs::read(selector).map_err(|_| invalid())?;
    let text = String::from_utf8(content.clone()).map_err(|_| invalid())?;
    let value: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let Value::Object(map) = &value else {
        return Err(invalid());
    };
    if map.len() != PAYLOAD_SELECTOR_FIELDS.len()
        || !PAYLOAD_SELECTOR_FIELDS
            .iter()
            .all(|field| map.contains_key(*field))
    {
        return Err(invalid());
    }
    let schema_ok = matches!(
        map.get("schema_version"),
        Some(Value::Number(n)) if !n.is_f64() && n.as_i64() == Some(PAYLOAD_SELECTOR_SCHEMA)
    );
    if !schema_ok {
        return Err(invalid());
    }
    if digest::canonical_json(value.clone())? != content {
        return Err(invalid());
    }
    let active = require_payload_generation_name(map.get("active").unwrap_or(&Value::Null))?;
    let predecessor = match map.get("predecessor") {
        None | Some(Value::Null) => None,
        Some(value) => Some(require_payload_generation_name(value)?),
    };
    if predecessor.as_deref() == Some(active.as_str()) {
        return Err(invalid());
    }
    Ok(PayloadSelection {
        active,
        predecessor,
    })
}
