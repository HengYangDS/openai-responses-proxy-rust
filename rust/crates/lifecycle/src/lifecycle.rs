//! Installation, supervision, and transaction lifecycle, ported from `lifecycle/`.

#![forbid(unsafe_code)]

pub mod artifact;
pub mod candidate;
pub mod command;
pub mod context;
pub mod deployment;
pub mod generation;
pub mod handoff;
pub mod native;
pub mod owned_files;
pub mod projection;
pub mod py;
pub mod records;
pub mod runtime_spec;
pub mod system_tools;
pub mod transaction;
pub mod watchdog;

use std::path::PathBuf;

use serde_json::Value;

/// Port of `path` (`lifecycle/command.py:37`).
pub fn path(home: String, environment: Value) -> Result<PathBuf, String> {
    command::path(&home, &environment)
}

/// Port of `status_without_payload` (`lifecycle/command.py:243`).
pub fn status_without_payload(command_path: PathBuf) -> Result<Value, String> {
    command::status_without_payload(&command_path)
}

/// Port of `validate_port` (`lifecycle/context.py:90`).
pub fn validate_port(port: i64) -> Result<i64, String> {
    context::validate_port(port)
}

/// Port of `fields_match` (`lifecycle/deployment/handoff.py:99`).
pub fn fields_match(actual: Value, expected: Value) -> Result<bool, String> {
    handoff::fields_match(&actual, &expected)
}

/// Port of `positive_int` (`lifecycle/deployment/handoff.py:104`).
pub fn positive_int(value: Value) -> Result<Value, String> {
    Ok(Value::Bool(handoff::positive_int(&value)))
}

/// Port of `carried_timeout_seconds` (`lifecycle/deployment/handoff.py:240`).
pub fn carried_timeout_seconds(timeout_seconds: f64) -> Result<i64, String> {
    handoff::carried_timeout_seconds(timeout_seconds)
}

/// Port of `runtime_supports_handoff` (`lifecycle/deployment/strategy.py:49`).
pub fn runtime_supports_handoff(runtime: Option<Value>) -> Result<bool, String> {
    handoff::runtime_supports_handoff(runtime.as_ref())
}

/// Port of `declared_files` (`lifecycle/owned_files.py:32`).
pub fn declared_files(manifest: Value) -> Result<Value, String> {
    owned_files::declared_files(&manifest)
}

/// Port of `current_inventory` (`lifecycle/owned_files.py:40`).
pub fn current_inventory(root: PathBuf) -> Result<Value, String> {
    owned_files::current_inventory(&root)
}

/// Port of `canonical_relative` (`lifecycle/owned_files.py:51`).
pub fn canonical_relative(value: Value, label: String) -> Result<String, String> {
    owned_files::canonical_relative(&value, &label)
}

/// Port of `regular_file` (`lifecycle/owned_files.py:70`).
pub fn regular_file(root: PathBuf, relative: String, label: String) -> Result<PathBuf, String> {
    owned_files::regular_file(&root, &relative, &label)
}

/// Port of `read_json_object` (`lifecycle/owned_files.py:201`).
pub fn read_json_object(target: PathBuf, label: String) -> Result<Value, String> {
    owned_files::read_json_object(&target, &label)
}

/// Port of `manifest_serving_payload_sha256` (`lifecycle/projection.py:118`).
pub fn manifest_serving_payload_sha256(file_digests: Value) -> Result<String, String> {
    projection::manifest_serving_payload_sha256(&file_digests)
}

/// Port of `manifest_for_digests` (`lifecycle/projection.py:126`).
pub fn manifest_for_digests(
    version: String,
    file_digests: Value,
    receipt_sha256: String,
) -> Result<Value, String> {
    projection::manifest_for_digests(&version, &file_digests, &receipt_sha256)
}

/// Port of `manifest_bytes` (`lifecycle/projection.py:141`).
pub fn manifest_bytes(manifest: Value) -> Result<Vec<u8>, String> {
    projection::manifest_bytes(&manifest)
}

/// Port of `removal_files` (`lifecycle/records.py:172`).
pub fn removal_files(journal: Value) -> Result<Value, String> {
    records::removal_files(&journal)
}

/// Port of `require_version` (`lifecycle/records.py:278`).
pub fn require_version(state: Value) -> Result<String, String> {
    records::require_version(&state)
}

/// Port of `require_command` (`lifecycle/records.py:286`).
pub fn require_command(state: Value) -> Result<String, String> {
    records::require_command(&state)
}

/// Port of `compare_versions` (`lifecycle/records.py:294`).
pub fn compare_versions(left: String, right: String) -> Result<i64, String> {
    records::compare_versions(&left, &right)
}

/// Port of `is_version` (`lifecycle/records.py:300`).
pub fn is_version(value: Value) -> Result<Value, String> {
    records::is_version(&value)
}

/// Port of `version_key` (`lifecycle/records.py:305`).
pub fn version_key(value: String) -> Result<Value, String> {
    records::version_key(&value)
}

/// Port of `environment` (`lifecycle/runtime_spec.py:105`).
pub fn environment(target: PathBuf) -> Result<Value, String> {
    runtime_spec::environment(&target)
}

/// Port of `from_executable` (`lifecycle/runtime_spec.py:141`).
pub fn from_executable(executable: Value) -> Result<PathBuf, String> {
    runtime_spec::from_executable(&executable)
}

/// Port of `reuses_retained_generation` (`lifecycle/transaction/completion.py:187`).
pub fn reuses_retained_generation(journal: Value) -> Result<bool, String> {
    transaction::completion::reuses_retained_generation(&journal)
}
