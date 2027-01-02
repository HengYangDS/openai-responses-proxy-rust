//! Native user-command path and exact projection ownership.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::identity;
use openai_responses_proxy_rust_serving::serving::digest;

use super::encoded;
use super::owned_files;

/// The command snapshot file name.
pub const SNAPSHOT_FILENAME: &str = "command.json";
/// The command snapshot schema version.
pub const SNAPSHOT_SCHEMA: i64 = 2;

/// The owned command path state recorded for rollback.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// `absent` or `owned`.
    pub state: String,
    /// The command path as recorded.
    pub path: String,
    /// The installed executable the command links to.
    pub target: String,
    /// `symlink` when the owned path is a symbolic link.
    pub kind: String,
    /// The device id of the owned link, or 0 when absent.
    pub device: i64,
    /// The inode of the owned link, or 0 when absent.
    pub inode: i64,
}

/// The user command path under `home/.local/bin`.
#[must_use]
pub fn path(home: &str) -> PathBuf {
    PathBuf::from(home)
        .join(".local")
        .join("bin")
        .join(identity::COMMAND_NAME)
}

/// The command status (`absent` or `foreign`) without an installed payload.
pub fn status_without_payload(command_path: &Path) -> errors::Result<Value> {
    let exists = std::fs::symlink_metadata(encoded::fs_path(command_path)).is_ok();
    let mut map = Map::new();
    map.insert(
        "state".to_string(),
        Value::String(if exists { "foreign" } else { "absent" }.to_string()),
    );
    map.insert("kind".to_string(), Value::Null);
    map.insert(
        "path".to_string(),
        Value::String(encoded::path_string(command_path)),
    );
    Ok(Value::Object(map))
}

fn lexists(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path)).is_ok()
}

fn resolve_loose(path: &Path) -> PathBuf {
    let text = encoded::path_string(path);
    let candidate = PathBuf::from(&text);
    match std::fs::canonicalize(encoded::fs_path(&candidate)) {
        Ok(resolved) => resolved,
        Err(_) => {
            if let Ok(real) = std::fs::read_link(encoded::fs_path(&candidate)) {
                if real.is_absolute() {
                    real
                } else {
                    candidate.parent().unwrap_or(Path::new(".")).join(real)
                }
            } else {
                encoded::realpath(&candidate)
            }
        }
    }
}

fn classify(command_path: &Path, target: &Path) -> (String, String) {
    if !lexists(command_path) {
        return ("absent".to_string(), String::new());
    }
    let link = std::fs::symlink_metadata(encoded::fs_path(command_path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if link && resolve_loose(command_path) == resolve_loose(target) {
        return ("owned".to_string(), "symlink".to_string());
    }
    ("foreign".to_string(), String::new())
}

/// Snapshot the command path towards `target`; refuses a path owned by another owner.
pub fn snapshot(command_path: &Path, target: &Path) -> errors::Result<Snapshot> {
    let (state, kind) = classify(command_path, target);
    if state == "foreign" {
        return Err(encoded::install_error(
            "command path is occupied by another owner",
        ));
    }
    if state == "absent" {
        return Ok(Snapshot {
            state: "absent".to_string(),
            path: encoded::path_string(command_path),
            target: encoded::path_string(target),
            kind: String::new(),
            device: 0,
            inode: 0,
        });
    }
    let metadata = match std::fs::symlink_metadata(encoded::fs_path(command_path)) {
        Ok(value) => value,
        Err(error) => return Err(digest::io_error_json(&error, command_path)),
    };
    Ok(Snapshot {
        state: "owned".to_string(),
        path: encoded::path_string(command_path),
        target: encoded::path_string(target),
        kind,
        device: std::os::unix::fs::MetadataExt::dev(&metadata) as i64,
        inode: std::os::unix::fs::MetadataExt::ino(&metadata) as i64,
    })
}

/// Canonical JSON bytes of a command snapshot.
pub fn snapshot_bytes(value: &Snapshot) -> errors::Result<Vec<u8>> {
    digest::canonical_json(json!({
        "schema_version": SNAPSHOT_SCHEMA,
        "state": value.state,
        "path": value.path,
        "target": value.target,
        "kind": value.kind,
        "device": value.device,
        "inode": value.inode,
    }))
}

/// Write the command snapshot under `root` with mode 0600.
pub fn write_snapshot(root: &Path, value: &Snapshot) -> errors::Result<()> {
    owned_files::write_bytes(
        &root.join(SNAPSHOT_FILENAME),
        &snapshot_bytes(value)?,
        0o600,
        None,
    )
}

fn is_int(value: &Value) -> bool {
    matches!(value, Value::Number(number) if !number.is_f64())
}

/// Read and validate the command snapshot under `root`, optionally checking its digest.
pub fn read_snapshot(root: &Path, expected_sha256: Option<&str>) -> errors::Result<Snapshot> {
    let value = owned_files::read_canonical_json(
        &root.join(SNAPSHOT_FILENAME),
        "command snapshot",
        expected_sha256,
    )?;
    let state = encoded::dict_get_or_null(&value, "state")?;
    let path = encoded::dict_get_or_null(&value, "path")?;
    let target = encoded::dict_get_or_null(&value, "target")?;
    let kind = encoded::dict_get_or_null(&value, "kind")?;
    let device = encoded::dict_get_or_null(&value, "device")?;
    let inode = encoded::dict_get_or_null(&value, "inode")?;
    let invalid = || encoded::install_error("command snapshot is invalid");
    let schema = encoded::dict_get_or_null(&value, "schema_version")?;
    let state_text = state.as_str().unwrap_or("");
    let path_text = path.as_str().unwrap_or("");
    let target_text = target.as_str().unwrap_or("");
    let kind_text = kind.as_str().unwrap_or("");
    let device_value = device.as_i64().unwrap_or(0);
    let inode_value = inode.as_i64().unwrap_or(0);
    if encoded::value_eq(&schema, &json!(SNAPSHOT_SCHEMA))
        && matches!(state_text, "absent" | "owned")
        && !path_text.is_empty()
        && path_text.starts_with('/')
        && !target_text.is_empty()
        && target_text.starts_with('/')
        && matches!(kind_text, "" | "symlink")
        && is_int(&device)
        && is_int(&inode)
        && !(state_text == "absent"
            && (kind.as_str().is_some_and(|text| !text.is_empty())
                || device_value != 0
                || inode_value != 0))
        && !(state_text == "owned"
            && (kind.as_str().is_none_or(|text| text.is_empty())
                || device_value == 0
                || inode_value == 0))
    {
        return Ok(Snapshot {
            state: state_text.to_string(),
            path: path_text.to_string(),
            target: target_text.to_string(),
            kind: kind_text.to_string(),
            device: device_value,
            inode: inode_value,
        });
    }
    Err(invalid())
}

fn matches_snapshot(command_path: &Path, previous: Option<&Snapshot>) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    if previous.state != "owned"
        || path_compare(&previous.path) != encoded::path_string(command_path)
        || !lexists(command_path)
    {
        return false;
    }
    let Ok(metadata) = std::fs::symlink_metadata(encoded::fs_path(command_path)) else {
        return false;
    };
    let (state, kind) = classify(command_path, Path::new(&previous.target));
    std::os::unix::fs::MetadataExt::dev(&metadata) as i64 == previous.device
        && std::os::unix::fs::MetadataExt::ino(&metadata) as i64 == previous.inode
        && state == "owned"
        && kind == previous.kind
}

fn path_compare(text: &str) -> String {
    encoded::path_string(Path::new(text))
}

fn remove_snapshot(command_path: &Path, previous: &Snapshot) -> errors::Result<()> {
    if !matches_snapshot(command_path, Some(previous)) {
        return Err(encoded::install_error("command path changed ownership"));
    }
    std::fs::remove_file(encoded::fs_path(command_path))
        .map_err(|_| encoded::install_error("native command removal failed"))
}

fn discard_temporary(temporary: &Path) {
    let _ = std::fs::remove_file(encoded::fs_path(temporary));
}

fn restore_snapshot(command_path: &Path, target: &Path, previous: &Snapshot) -> errors::Result<()> {
    if previous.kind != "symlink" {
        return Err(encoded::install_error("command snapshot kind is invalid"));
    }
    let parent = command_path.parent().unwrap_or(Path::new("."));
    let name = command_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = parent.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        encoded::uuid_hex32()
    ));
    let result = (|| -> errors::Result<()> {
        std::fs::create_dir_all(encoded::fs_path(parent))
            .map_err(|_| encoded::install_error("native command restoration failed"))?;
        symlink(target, encoded::fs_path(&temporary))
            .map_err(|_| encoded::install_error("native command restoration failed"))?;
        std::fs::rename(encoded::fs_path(&temporary), encoded::fs_path(command_path))
            .map_err(|_| encoded::install_error("native command restoration failed"))?;
        Ok(())
    })();
    discard_temporary(&temporary);
    result
}

/// Link the command path to the installed `target`, replacing an owned previous path.
pub fn project(
    command_path: &Path,
    target: &Path,
    previous: Option<&Snapshot>,
) -> errors::Result<()> {
    let target_meta = std::fs::symlink_metadata(encoded::fs_path(target));
    let target_ok = target_meta
        .as_ref()
        .map(|metadata| metadata.file_type().is_file())
        .unwrap_or(false);
    if !target_ok {
        return Err(encoded::install_error(
            "installed command target is not a regular file",
        ));
    }
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" && !matches_snapshot(command_path, previous) {
        return Err(encoded::install_error(
            "command path is occupied by another owner",
        ));
    }
    let previous_path = previous
        .map(|value| PathBuf::from(&value.path))
        .unwrap_or_else(|| command_path.to_path_buf());
    let owned_previous = previous.filter(|value| {
        encoded::path_string(&previous_path) != encoded::path_string(command_path)
            && value.state == "owned"
    });
    if state == "owned" {
        if let Some(owned) = owned_previous {
            remove_snapshot(&previous_path, owned)?;
        }
        return Ok(());
    }
    let name = command_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = command_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!(
            ".{name}.tmp-{}-{}",
            std::process::id(),
            encoded::uuid_hex32()
        ));
    let mut removed_previous = false;
    let result = (|| -> errors::Result<()> {
        if let Some(parent) = command_path.parent() {
            std::fs::create_dir_all(encoded::fs_path(parent))
                .map_err(|error| digest::io_error_json(&error, parent))?;
        }
        symlink(target, encoded::fs_path(&temporary))
            .map_err(|error| digest::io_error_json(&error, &temporary))?;
        if let Some(owned) = owned_previous {
            remove_snapshot(&previous_path, owned)?;
            removed_previous = true;
        }
        std::fs::rename(encoded::fs_path(&temporary), encoded::fs_path(command_path))
            .map_err(|error| digest::io_error_json(&error, command_path))?;
        Ok(())
    })();
    discard_temporary(&temporary);
    if let Err(detail) = result {
        if removed_previous
            && let Some(owned) = owned_previous
            && let Err(restore_error) =
                restore_snapshot(&previous_path, Path::new(&owned.target), owned)
        {
            return Err(encoded::install_error(format!(
                "native command projection failed: {detail}; restoring the previous command link also failed: {restore_error}"
            )));
        }
        return Err(encoded::install_error(format!(
            "native command projection failed: {detail}"
        )));
    }
    if classify(command_path, target).0 != "owned" {
        return Err(encoded::install_error(
            "native command projection ownership is unproved",
        ));
    }
    Ok(())
}

/// Check that the command path can be detached from its current owner and return its state.
pub fn require_detachable(
    command_path: &Path,
    target: &Path,
    previous: &Snapshot,
) -> errors::Result<String> {
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" && !matches_snapshot(command_path, Some(previous)) {
        return Err(encoded::install_error("command path changed ownership"));
    }
    Ok(state)
}

/// Remove the owned command link when present.
pub fn detach(command_path: &Path, target: &Path, previous: &Snapshot) -> errors::Result<()> {
    if require_detachable(command_path, target, previous)? == "absent" {
        return Ok(());
    }
    std::fs::remove_file(encoded::fs_path(command_path))
        .map_err(|_| encoded::install_error("native command removal failed"))
}

/// Check that a previous snapshot can be restored over the current command path.
pub fn require_restorable(
    command_path: &Path,
    target: &Path,
    previous: &Snapshot,
) -> errors::Result<()> {
    let previous_path = Path::new(&previous.path);
    if previous.state == "owned" && matches_snapshot(previous_path, Some(previous)) {
        return Ok(());
    }
    if classify(command_path, target).0 == "foreign" {
        return Err(encoded::install_error("command path changed ownership"));
    }
    Ok(())
}

/// Restore the previous command snapshot when it is owned.
pub fn restore(command_path: &Path, target: &Path, previous: &Snapshot) -> errors::Result<()> {
    require_restorable(command_path, target, previous)?;
    let previous_path = Path::new(&previous.path);
    if previous.state == "owned" && matches_snapshot(previous_path, Some(previous)) {
        return Ok(());
    }
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" {
        return Err(encoded::install_error("command path changed ownership"));
    }
    if state == "owned" {
        std::fs::remove_file(encoded::fs_path(command_path))
            .map_err(|_| encoded::install_error("native command restoration failed"))?;
    }
    if previous.state == "owned" {
        restore_snapshot(previous_path, Path::new(&previous.target), previous)?;
    }
    Ok(())
}

/// Remove the owned command link; returns whether a link was removed.
pub fn remove(command_path: &Path, target: &Path) -> errors::Result<bool> {
    let (state, _kind) = classify(command_path, target);
    if state == "absent" {
        return Ok(false);
    }
    if state == "foreign" {
        return Err(encoded::install_error("command path changed ownership"));
    }
    std::fs::remove_file(encoded::fs_path(command_path))
        .map_err(|_| encoded::install_error("native command removal failed"))?;
    Ok(true)
}

/// The command status object with `state`, `kind` and `path`.
pub fn status(command_path: &Path, target: &Path) -> errors::Result<Value> {
    let (state, kind) = classify(command_path, target);
    let mut map = Map::new();
    map.insert("state".to_string(), Value::String(state));
    map.insert(
        "kind".to_string(),
        if kind.is_empty() {
            Value::Null
        } else {
            Value::String(kind)
        },
    );
    map.insert(
        "path".to_string(),
        Value::String(encoded::path_string(command_path)),
    );
    Ok(Value::Object(map))
}

/// Refuse when any file exists at the command path.
pub fn require_absent(command_path: &Path) -> errors::Result<()> {
    if lexists(command_path) {
        return Err(encoded::install_error("command path changed ownership"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_uses_the_home_local_bin_directory() {
        assert_eq!(
            path("/home/alice"),
            PathBuf::from("/home/alice/.local/bin/openai-responses-proxy-rust")
        );
        assert_eq!(
            path("/home/alice/"),
            PathBuf::from("/home/alice/.local/bin/openai-responses-proxy-rust")
        );
    }

    #[test]
    fn status_without_payload_reports_the_normalized_path() {
        let value = status_without_payload(Path::new("/definitely/missing/path")).unwrap();
        assert_eq!(
            value,
            json!({"state": "absent", "kind": null, "path": "/definitely/missing/path"})
        );
    }
}
