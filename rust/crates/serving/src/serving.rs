//! Local HTTP serving, routes, and runtime identity for the proxy.

#![forbid(unsafe_code)]

use openai_responses_proxy_rust_runtime::errors;
pub mod control;
pub mod digest;
pub mod entrypoint;
pub mod identity;
pub mod inventory;
pub mod roles;
pub mod server;
#[cfg(test)]
mod tests;
pub mod transport;

use std::path::PathBuf;

use serde_json::Value;

pub fn canonical_json(value: Value) -> errors::Result<Vec<u8>> {
    digest::canonical_json(value)
}

pub fn aggregate_file_digests_sha256(file_digests: Value) -> errors::Result<String> {
    digest::aggregate_file_digests_sha256(file_digests)
}

pub fn sha256_file(path: PathBuf) -> errors::Result<String> {
    digest::sha256_file(&path)
}

pub fn is_sha256(value: Value) -> errors::Result<Value> {
    Ok(Value::Bool(digest::is_sha256(&value)))
}

pub fn loaded_serving_payload_sha256() -> errors::Result<Option<String>> {
    Ok(entrypoint::loaded_serving_payload_sha256())
}

pub fn release_receipt_sha256() -> errors::Result<Option<String>> {
    Ok(entrypoint::release_receipt_sha256())
}

pub fn payload_manifest_sha256() -> errors::Result<Option<String>> {
    Ok(entrypoint::payload_manifest_sha256())
}

pub fn release_version() -> errors::Result<String> {
    Ok(entrypoint::release_version())
}

pub fn runtime_payload_matches(runtime: Value, expected: Value) -> errors::Result<bool> {
    identity::runtime_payload_matches(&runtime, &expected)
}

pub fn is_payload_generation_name(value: Value) -> errors::Result<Value> {
    Ok(Value::Bool(identity::is_payload_generation_name(&value)))
}

pub fn require_payload_generation_name(value: Value) -> errors::Result<String> {
    identity::require_payload_generation_name(&value)
}

pub fn is_runtime_file(relative: String) -> errors::Result<bool> {
    Ok(inventory::is_runtime_file(&relative))
}

pub fn installed_executable(root: String) -> errors::Result<String> {
    Ok(inventory::installed_executable(&root))
}

pub fn validated_serving_payload_sha256(file_digests: Value) -> errors::Result<String> {
    inventory::validated_serving_payload_sha256(file_digests)
}
