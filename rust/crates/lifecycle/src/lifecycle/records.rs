//! Journal and installed-state persistence for payload transactions, ported from `records.py`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::{digest, identity, inventory};

use super::context::InstallationContext;
use super::owned_files;
use super::py;

mod versions;
pub use self::versions::{compare_versions, is_version, is_version_text, version_key};

pub const INSTALLED_RELEASE_STATE_SCHEMA: i64 = 1;
pub const TRANSACTION_JOURNAL_SCHEMA: i64 = 7;
pub const TERMINAL_STATES: [&str; 4] = ["closed", "rolled_back", "finalized", "purged"];

pub fn transaction_root(ctx: &InstallationContext) -> PathBuf {
    PathBuf::from(py::py_path_string(Path::new(&format!(
        "{}.transaction",
        ctx.install_dir
    ))))
}

pub fn installed_path(ctx: &InstallationContext) -> PathBuf {
    Path::new(&ctx.install_dir).join(inventory::INSTALLED_RELEASE_STATE_FILENAME)
}

pub fn journal_path(ctx: &InstallationContext) -> PathBuf {
    PathBuf::from(format!(
        "{}.json",
        py::py_path_string(&transaction_root(ctx))
    ))
}

fn error_message(error: &str) -> &str {
    error
        .strip_prefix("openai_responses_proxy_rust.errors.InstallError: ")
        .unwrap_or(error)
}

fn exists_or_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path)).is_ok()
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

fn is_file(path: &Path) -> bool {
    std::fs::metadata(py::fs_path(path))
        .map(|metadata| metadata.is_file())
        .unwrap_or(false)
}

fn is_dir(path: &Path) -> bool {
    std::fs::metadata(py::fs_path(path))
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

/// Port of `status` (`records.py:41`).
pub fn status(ctx: &InstallationContext) -> Result<Option<Value>, String> {
    let root = transaction_root(ctx);
    let journal_path = journal_path(ctx);
    if !exists_or_symlink(&root) && !exists_or_symlink(&journal_path) {
        return Ok(None);
    }
    let journal = match read_journal(ctx) {
        Ok(value) => value,
        Err(error) => {
            let mut map = Map::new();
            map.insert("state".to_string(), json!("invalid"));
            map.insert(
                "detail".to_string(),
                json!(error_message(&error).to_string()),
            );
            return Ok(Some(Value::Object(map)));
        }
    };
    let allowed = [
        "transaction_id",
        "version",
        "receipt_sha256",
        "state",
        "fresh",
        "previous_generation",
        "previous_predecessor",
        "phase",
    ];
    let mut result = Map::new();
    if let Some(map) = py::dict_view(&journal) {
        for key in allowed {
            if let Some(value) = map.get(key) {
                result.insert(key.to_string(), value.clone());
            }
        }
    }
    Ok(Some(Value::Object(result)))
}

fn journal_invalid() -> String {
    py::install_error("payload transaction journal fields are invalid")
}

/// Port of `read_journal` (`records.py:64`).
pub fn read_journal(ctx: &InstallationContext) -> Result<Value, String> {
    let root = transaction_root(ctx);
    if is_symlink(&root) {
        return Err(py::install_error(
            "payload transaction root is a symbolic link",
        ));
    }
    if exists_or_symlink(&root) && !is_dir(&root) {
        return Err(py::install_error(
            "payload transaction root is not a directory",
        ));
    }
    let path = journal_path(ctx);
    if is_symlink(&path) {
        return Err(py::install_error(
            "payload transaction journal is a symbolic link",
        ));
    }
    if !exists_or_symlink(&path) {
        return Err(py::install_error("payload transaction journal is missing"));
    }
    if !is_file(&path) {
        return Err(py::install_error(
            "payload transaction journal is not a regular file",
        ));
    }
    let content = std::fs::read(py::fs_path(&path))
        .map_err(|_| py::install_error("payload transaction journal could not be read"))?;
    let text = String::from_utf8(content.clone())
        .map_err(|_| py::install_error("payload transaction journal is malformed JSON"))?;
    let journal: Value = serde_json::from_str(&text)
        .map_err(|_| py::install_error("payload transaction journal is malformed JSON"))?;
    if py::dict_view(&journal).is_none() {
        return Err(journal_invalid());
    }
    let canonical = digest::canonical_json(journal.clone()).map_err(|_| journal_invalid())?;
    if canonical != content {
        return Err(py::install_error(
            "payload transaction journal is not canonical JSON",
        ));
    }
    let map = py::dict_view(&journal).cloned().unwrap_or_default();
    if !py::py_eq(
        map.get("schema_version").unwrap_or(&Value::Null),
        &json!(TRANSACTION_JOURNAL_SCHEMA),
    ) {
        return Err(py::install_error(
            "payload transaction journal schema is unsupported",
        ));
    }
    let required = [
        "schema_version",
        "state",
        "transaction_id",
        "version",
        "receipt_sha256",
        "fresh",
    ];
    let allowed = [
        "schema_version",
        "state",
        "transaction_id",
        "version",
        "receipt_sha256",
        "fresh",
        "previous_generation",
        "previous_predecessor",
        "phase",
        "reason",
        "files",
        "snapshot_sha256",
    ];
    let state_value = map.get("state").cloned().unwrap_or(Value::Null);
    let transaction_id = map.get("transaction_id").cloned().unwrap_or(Value::Null);
    let version = map.get("version").cloned().unwrap_or(Value::Null);
    let receipt_sha256 = map.get("receipt_sha256").cloned().unwrap_or(Value::Null);
    let fresh = map.get("fresh").cloned().unwrap_or(Value::Null);
    let reason = map.get("reason").cloned().unwrap_or(Value::Null);
    let previous_generation = map
        .get("previous_generation")
        .cloned()
        .unwrap_or(Value::Null);
    let previous_predecessor = map
        .get("previous_predecessor")
        .cloned()
        .unwrap_or(Value::Null);
    let phase = map.get("phase").cloned().unwrap_or(Value::Null);
    let snapshot_sha256 = map.get("snapshot_sha256").cloned().unwrap_or(Value::Null);
    let state_text = state_value.as_str();
    let valid_states = [
        "prepared",
        "materialized",
        "activated",
        "recovery_required",
        "closed",
        "rolled_back",
        "finalized",
        "purged",
    ];
    let bad = !required.iter().all(|key| map.contains_key(*key))
        || map.keys().any(|key| !allowed.contains(&key.as_str()))
        || state_text.is_none()
        || !(phase.is_null() || phase.is_string())
        || !state_text.is_some_and(|state| valid_states.contains(&state))
        || !identity::is_payload_generation_name(&transaction_id)
        || !is_version_text(version.as_str().unwrap_or(""))
        || !digest::is_sha256(&receipt_sha256)
        || !matches!(fresh, Value::Bool(_))
        || (!previous_generation.is_null()
            && !identity::is_payload_generation_name(&previous_generation))
        || (!previous_predecessor.is_null()
            && !identity::is_payload_generation_name(&previous_predecessor))
        || (!previous_predecessor.is_null() && previous_generation.is_null())
        || (!reason.is_null()
            && (!matches!(reason, Value::String(_)) || reason.as_str() == Some("")))
        || (state_text == Some("recovery_required")) != !reason.is_null()
        || (state_text == Some("recovery_required"))
            != matches!(phase.as_str(), Some("materialized" | "activated"))
        || (state_text != Some("recovery_required") && !phase.is_null())
        || (matches!(
            state_text,
            Some("materialized" | "activated" | "recovery_required" | "finalized")
        ) && snapshot_sha256.is_null())
        || (map.contains_key("snapshot_sha256") && !digest::is_sha256(&snapshot_sha256));
    if bad {
        return Err(journal_invalid());
    }
    let state = state_text.unwrap_or("");
    if state == "purged" {
        if is_dir(&root) {
            return Err(py::install_error(
                "payload removal has an unexpected transaction directory",
            ));
        }
        removal_files(&journal)?;
    } else if map.contains_key("files") {
        let files = removal_files_value(&journal)?;
        if state == "closed" {
            return Err(journal_invalid());
        }
        if state != "finalized" {
            let prefix = format!(
                "{}/{}/",
                identity::PAYLOAD_GENERATIONS_DIRNAME,
                transaction_id.as_str().unwrap_or("")
            );
            if files.keys().any(|name| !name.starts_with(&prefix)) {
                return Err(py::install_error(
                    "payload transaction disposal generation is invalid",
                ));
            }
        }
    } else if !matches!(state, "closed" | "finalized") {
        return Err(py::install_error(
            "payload transaction disposal inventory is missing",
        ));
    }
    if !is_dir(&root) && !TERMINAL_STATES.contains(&state) && state != "prepared" {
        return Err(py::install_error(
            "payload transaction root is not a directory",
        ));
    }
    Ok(journal)
}

fn removal_files_value(journal: &Value) -> Result<Map<String, Value>, String> {
    let files = py::dict_get(journal, "files")?.unwrap_or(Value::Null);
    let state = py::dict_get_or_null(journal, "state")?;
    let Some(map) = py::dict_view(&files) else {
        return Err(py::install_error("payload removal inventory is invalid"));
    };
    if map.is_empty() && py::py_eq(&state, &json!("purged")) {
        return Err(py::install_error("payload removal inventory is invalid"));
    }
    let mut result = Map::new();
    for (name, expected) in map {
        let relative =
            owned_files::canonical_relative(&Value::String(name.clone()), "payload removal")?;
        let (head, rest) = match relative.split_once('/') {
            Some((head, rest)) => (head, rest),
            None => (relative.as_str(), ""),
        };
        let member = if head == identity::PAYLOAD_GENERATIONS_DIRNAME {
            let Some((generation_name, member_part)) = rest.split_once('/') else {
                return Err(py::install_error("payload removal generation is invalid"));
            };
            if !identity::is_payload_generation_name_text(generation_name) {
                return Err(py::install_error("payload removal generation is invalid"));
            }
            member_part
        } else {
            relative.as_str()
        };
        let is_metadata = owned_files::OWNED_PAYLOAD_METADATA.contains(&member);
        let is_state_name = relative == inventory::INSTALLED_RELEASE_STATE_FILENAME
            || relative == identity::PAYLOAD_SELECTOR_FILENAME;
        if (!is_metadata && !is_state_name && !inventory::is_runtime_file(member))
            || !digest::is_sha256(expected)
        {
            return Err(py::install_error(
                "payload removal file identity is invalid",
            ));
        }
        result.insert(relative, expected.clone());
    }
    Ok(result)
}

/// Port of `removal_files` (`records.py:172`).
pub fn removal_files(journal: &Value) -> Result<Value, String> {
    Ok(Value::Object(removal_files_value(journal)?))
}

pub struct JournalWrite {
    pub transaction_id: String,
    pub version: String,
    pub receipt_sha256: String,
    pub state: String,
    pub fresh: bool,
    pub previous_generation: Option<String>,
    pub previous_predecessor: Option<String>,
    pub phase: Option<String>,
    pub reason: Option<String>,
    pub files: Option<Map<String, Value>>,
    pub snapshot_sha256: Option<String>,
}

/// Port of `write_journal` (`records.py:201`).
pub fn write_journal(ctx: &InstallationContext, write: JournalWrite) -> Result<(), String> {
    let mut journal = Map::new();
    journal.insert(
        "schema_version".to_string(),
        json!(TRANSACTION_JOURNAL_SCHEMA),
    );
    journal.insert("transaction_id".to_string(), json!(write.transaction_id));
    journal.insert("version".to_string(), json!(write.version));
    journal.insert("receipt_sha256".to_string(), json!(write.receipt_sha256));
    journal.insert("state".to_string(), json!(write.state));
    journal.insert("fresh".to_string(), json!(write.fresh));
    if let Some(reason) = write.reason {
        journal.insert("reason".to_string(), json!(reason));
    }
    if let Some(previous) = write.previous_generation {
        journal.insert("previous_generation".to_string(), json!(previous));
    }
    if let Some(previous) = write.previous_predecessor {
        journal.insert("previous_predecessor".to_string(), json!(previous));
    }
    if let Some(phase) = write.phase {
        journal.insert("phase".to_string(), json!(phase));
    }
    if let Some(snapshot) = write.snapshot_sha256 {
        journal.insert("snapshot_sha256".to_string(), json!(snapshot));
    }
    if let Some(files) = write.files {
        journal.insert("files".to_string(), Value::Object(files));
        removal_files(&Value::Object(journal.clone()))?;
    }
    store_journal(ctx, &Value::Object(journal))
}

/// Port of `store_journal` (`records.py:241`).
pub fn store_journal(ctx: &InstallationContext, journal: &Value) -> Result<(), String> {
    let encoded = digest::canonical_json(journal.clone())?;
    owned_files::write_bytes(&journal_path(ctx), &encoded, 0o600, None)
}

/// Port of `remove_stale_journal_temporaries` (`records.py:246`).
pub fn remove_stale_journal_temporaries(ctx: &InstallationContext) -> Result<(), String> {
    let journal = journal_path(ctx);
    let parent = match journal.parent() {
        Some(path) if !path.as_os_str().is_empty() => path.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = journal
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    owned_files::remove_stale_temporaries(&parent, &name)
}

/// Port of `read_installed` (`records.py:256`).
pub fn read_installed(ctx: &InstallationContext) -> Result<Option<Value>, String> {
    let path = installed_path(ctx);
    if !exists_or_symlink(&path) {
        return Ok(None);
    }
    if is_symlink(&path) || !is_file(&path) {
        return Err(py::install_error("installed release state is invalid"));
    }
    let state = owned_files::read_canonical_json(&path, "installed release state", None)?;
    let map = py::dict_view(&state).cloned().unwrap_or_default();
    if !py::py_eq(
        map.get("schema_version").unwrap_or(&Value::Null),
        &json!(INSTALLED_RELEASE_STATE_SCHEMA),
    ) {
        return Err(py::install_error(
            "installed release state schema is unsupported",
        ));
    }
    let transaction_id = map.get("transaction_id").cloned().unwrap_or(Value::Null);
    let receipt = map.get("receipt_sha256").cloned().unwrap_or(Value::Null);
    let runtime = map.get("runtime").cloned().unwrap_or(Value::Null);
    if !matches!(transaction_id, Value::String(ref text) if !text.is_empty())
        || !digest::is_sha256(&receipt)
        || py::dict_view(&runtime).is_none()
    {
        return Err(py::install_error("installed release state is invalid"));
    }
    require_version(&state)?;
    require_command(&state)?;
    Ok(Some(state))
}

/// Port of `require_version` (`records.py:278`).
pub fn require_version(state: &Value) -> Result<String, String> {
    let version = py::dict_get(state, "version")?.unwrap_or(Value::Null);
    match version {
        Value::String(text) if is_version_text(&text) => Ok(text),
        _ => Err(py::install_error(
            "installed release state version is invalid",
        )),
    }
}

/// Port of `require_command` (`records.py:286`).
pub fn require_command(state: &Value) -> Result<String, String> {
    let command = py::dict_get(state, "command")?.unwrap_or(Value::Null);
    match command {
        Value::String(text) if !text.is_empty() && text.starts_with('/') => Ok(text),
        _ => Err(py::install_error(
            "installed release state command path is invalid",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_keys_order_numerically_and_reject_non_strict_forms() {
        assert_eq!(compare_versions("1.10.0", "1.9.9").unwrap(), 1);
        assert_eq!(compare_versions("1.2.3", "1.2.3").unwrap(), 0);
        assert_eq!(version_key("1.2.3").unwrap(), json!({"$tuple": [1, 2, 3]}));
        for bad in ["01.2.3", "1.2", "1.2.3.4", "1.2.3\n"] {
            assert!(version_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn removal_files_accepts_generation_members_and_metadata() {
        let journal = json!({"state": "prepared", "files": {
            "generations/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/bin/openai-responses-proxy-rust": "0".repeat(64),
            "release-install-state.json": "1".repeat(64),
        }});
        let files = removal_files(&journal).unwrap();
        assert_eq!(files.as_object().map(|map| map.len()), Some(2));
    }
}
