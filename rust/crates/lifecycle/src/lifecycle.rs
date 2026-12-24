//! Installation, supervision, and transaction lifecycle.

#![forbid(unsafe_code)]

pub mod artifact;
pub mod candidate;
pub mod command;
pub mod context;
pub mod deployment;
pub mod encoded;
pub mod generation;
pub mod handoff;
pub mod native;
pub mod owned_files;
pub mod projection;
pub mod records;
pub mod runtime_spec;
pub mod system_tools;
pub mod transaction;
pub mod watchdog;

use std::path::PathBuf;

use serde_json::Value;

pub fn path(home: String, environment: Value) -> Result<PathBuf, String> {
    command::path(&home, &environment)
}

pub fn status_without_payload(command_path: PathBuf) -> Result<Value, String> {
    command::status_without_payload(&command_path)
}

pub fn validate_port(port: i64) -> Result<i64, String> {
    context::validate_port(port)
}

pub fn fields_match(actual: Value, expected: Value) -> Result<bool, String> {
    handoff::fields_match(&actual, &expected)
}

pub fn positive_int(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(handoff::positive_int(&value)))
}

pub fn carried_timeout_seconds(timeout_seconds: f64) -> Result<i64, String> {
    handoff::carried_timeout_seconds(timeout_seconds)
}

pub fn runtime_supports_handoff(runtime: Option<Value>) -> Result<bool, String> {
    handoff::runtime_supports_handoff(runtime.as_ref())
}

pub fn declared_files(manifest: Value) -> Result<Value, String> {
    owned_files::declared_files(&manifest)
}

pub fn current_inventory(root: PathBuf) -> Result<Value, String> {
    owned_files::current_inventory(&root)
}

pub fn canonical_relative(value: Value, label: String) -> Result<String, String> {
    owned_files::canonical_relative(&value, &label)
}

pub fn regular_file(root: PathBuf, relative: String, label: String) -> Result<PathBuf, String> {
    owned_files::regular_file(&root, &relative, &label)
}

pub fn read_json_object(target: PathBuf, label: String) -> Result<Value, String> {
    owned_files::read_json_object(&target, &label)
}

pub fn manifest_serving_payload_sha256(file_digests: Value) -> Result<String, String> {
    projection::manifest_serving_payload_sha256(&file_digests)
}

pub fn manifest_for_digests(
    version: String,
    file_digests: Value,
    receipt_sha256: String,
) -> Result<Value, String> {
    projection::manifest_for_digests(&version, &file_digests, &receipt_sha256)
}

pub fn manifest_bytes(manifest: Value) -> Result<Vec<u8>, String> {
    projection::manifest_bytes(&manifest)
}

pub fn removal_files(journal: Value) -> Result<Value, String> {
    records::removal_files(&journal)
}

pub fn require_version(state: Value) -> Result<String, String> {
    records::require_version(&state)
}

pub fn require_command(state: Value) -> Result<String, String> {
    records::require_command(&state)
}

pub fn compare_versions(left: String, right: String) -> Result<i64, String> {
    records::compare_versions(&left, &right)
}

pub fn is_version(value: Value) -> Result<Value, String> {
    records::is_version(&value)
}

pub fn version_key(value: String) -> Result<Value, String> {
    records::version_key(&value)
}

pub fn environment(target: PathBuf) -> Result<Value, String> {
    runtime_spec::environment(&target)
}

pub fn from_executable(executable: Value) -> Result<PathBuf, String> {
    runtime_spec::from_executable(&executable)
}

pub fn reuses_retained_generation(journal: Value) -> Result<bool, String> {
    transaction::completion::reuses_retained_generation(&journal)
}
