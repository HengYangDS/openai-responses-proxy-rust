//! Local HTTP serving, routes, and handoff for the proxy.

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

pub fn canonical_json(value: Value) -> Result<Vec<u8>, String> {
    digest::canonical_json(value)
}

pub fn aggregate_file_digests_sha256(file_digests: Value) -> Result<String, String> {
    digest::aggregate_file_digests_sha256(file_digests)
}

pub fn sha256_file(path: PathBuf) -> Result<String, String> {
    digest::sha256_file(&path)
}

pub fn is_sha256(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(digest::is_sha256(&value)))
}

pub fn loaded_serving_payload_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::loaded_serving_payload_sha256())
}

pub fn release_receipt_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::release_receipt_sha256())
}

pub fn payload_manifest_sha256() -> Result<Option<String>, String> {
    Ok(entrypoint::payload_manifest_sha256())
}

pub fn release_version() -> Result<String, String> {
    Ok(entrypoint::release_version())
}

pub fn validate_transition(current_state: String, target_state: String) -> Result<bool, String> {
    Ok(handoff::transaction::validate_transition(
        &current_state,
        &target_state,
    ))
}

pub fn runtime_payload_matches(runtime: Value, expected: Value) -> Result<bool, String> {
    identity::runtime_payload_matches(&runtime, &expected)
}

pub fn selected_payload_executable(executable: PathBuf) -> Result<PathBuf, String> {
    identity::selected_payload_executable(&executable)
}

pub fn is_payload_generation_name(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(identity::is_payload_generation_name(&value)))
}

pub fn require_payload_generation_name(value: Value) -> Result<String, String> {
    identity::require_payload_generation_name(&value)
}

pub fn is_earlier_payload_shape(executable: PathBuf) -> Result<bool, String> {
    Ok(identity::is_earlier_payload_shape(&executable))
}

pub fn is_runtime_file(relative: String) -> Result<bool, String> {
    Ok(inventory::is_runtime_file(&relative))
}

pub fn installed_executable(root: String) -> Result<String, String> {
    Ok(inventory::installed_executable(&root))
}

pub fn validated_serving_payload_sha256(file_digests: Value) -> Result<String, String> {
    inventory::validated_serving_payload_sha256(file_digests)
}
