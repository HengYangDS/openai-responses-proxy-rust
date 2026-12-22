//! Local HTTP serving, routes, and handoff for the proxy, ported from `serving/`.

#![forbid(unsafe_code)]

pub mod control;
pub mod digest;
pub mod entrypoint;
pub mod handoff;
pub mod identity;
pub mod inventory;
pub mod roles;
pub mod server;
#[cfg(test)]
mod tests;
pub mod transport;

use std::path::PathBuf;

use serde_json::Value;

/// Port of `canonical_json` (`serving/digest.py:25`).
pub fn canonical_json(value: Value) -> Result<Vec<u8>, String> {
    digest::canonical_json(value)
}

/// Port of `aggregate_file_digests_sha256` (`serving/digest.py:36`).
pub fn aggregate_file_digests_sha256(file_digests: Value) -> Result<String, String> {
    digest::aggregate_file_digests_sha256(file_digests)
}

/// Port of `sha256_file` (`serving/digest.py:55`).
pub fn sha256_file(path: PathBuf) -> Result<String, String> {
    digest::sha256_file(&path)
}

/// Port of `is_sha256` (`serving/digest.py:64`).
pub fn is_sha256(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(digest::is_sha256(&value)))
}

/// Port of `loaded_serving_payload_sha256` (`serving/entrypoint.py:61`).
pub fn loaded_serving_payload_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::loaded_serving_payload_sha256())
}

/// Port of `release_receipt_sha256` (`serving/entrypoint.py:67`).
pub fn release_receipt_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::release_receipt_sha256())
}

/// Port of `payload_manifest_sha256` (`serving/entrypoint.py:73`).
pub fn payload_manifest_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::payload_manifest_sha256())
}

/// Port of `release_version` (`serving/entrypoint.py:79`).
pub fn release_version() -> Result<String, String> {
    Ok(entrypoint::release_version())
}

/// Port of `validate_transition` (`serving/handoff/transaction.py:115`).
pub fn validate_transition(current_state: String, target_state: String) -> Result<bool, String> {
    Ok(handoff::transaction::validate_transition(
        &current_state,
        &target_state,
    ))
}

/// Port of `runtime_payload_matches` (`serving/identity.py:60`).
pub fn runtime_payload_matches(runtime: Value, expected: Value) -> Result<bool, String> {
    identity::runtime_payload_matches(&runtime, &expected)
}

/// Port of `selected_payload_executable` (`serving/identity.py:86`).
pub fn selected_payload_executable(executable: PathBuf) -> Result<PathBuf, String> {
    identity::selected_payload_executable(&executable)
}

/// Port of `is_payload_generation_name` (`serving/identity.py:135`).
pub fn is_payload_generation_name(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(identity::is_payload_generation_name(&value)))
}

/// Port of `require_payload_generation_name` (`serving/identity.py:140`).
pub fn require_payload_generation_name(value: Value) -> Result<String, String> {
    identity::require_payload_generation_name(&value)
}

/// Port of `is_earlier_payload_shape` (`serving/identity.py:166`).
pub fn is_earlier_payload_shape(executable: PathBuf) -> Result<bool, String> {
    Ok(identity::is_earlier_payload_shape(&executable))
}

/// Port of `is_runtime_file` (`serving/inventory.py:27`).
pub fn is_runtime_file(relative: String) -> Result<bool, String> {
    Ok(inventory::is_runtime_file(&relative))
}

/// Port of `installed_executable` (`serving/inventory.py:37`).
pub fn installed_executable(root: String) -> Result<String, String> {
    Ok(inventory::installed_executable(&root))
}

/// Port of `validated_serving_payload_sha256` (`serving/inventory.py:42`).
pub fn validated_serving_payload_sha256(file_digests: Value) -> Result<String, String> {
    inventory::validated_serving_payload_sha256(file_digests)
}
