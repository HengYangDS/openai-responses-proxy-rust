//! Native user-command path and exact projection ownership, ported from `command.py`.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::identity;
use openai_responses_proxy_rust_serving::serving::digest;

use super::owned_files;
use super::py;

pub const SNAPSHOT_FILENAME: &str = "command.json";
pub const SNAPSHOT_SCHEMA: i64 = 2;

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub state: String,
    pub path: String,
    pub target: String,
    pub kind: String,
    pub device: i64,
    pub inode: i64,
}

fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn expand_user(text: &str) -> String {
    if text == "~" || text.starts_with("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        if text.len() > 1 {
            format!("{home}/{}", &text[2..])
        } else {
            home
        }
    } else {
        text.to_string()
    }
}

/// Port of `path` (`command.py:37`).
pub fn path(home: &str, environment: &Value) -> Result<PathBuf, String> {
    let configured = match py::dict_get(environment, "XDG_BIN_HOME")? {
        Some(value) if is_true(&value) => match value {
            Value::String(text) => text,
            other => {
                return Err(format!(
                    "TypeError: argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{}'",
                    py::type_name(&other)
                ));
            }
        },
        _ => String::new(),
    };
    let directory = if !configured.is_empty() {
        let expanded = expand_user(&configured);
        if !expanded.starts_with('/') {
            return Err(py::install_error("XDG_BIN_HOME must be absolute"));
        }
        PathBuf::from(expanded)
    } else {
        PathBuf::from(home).join(".local").join("bin")
    };
    Ok(directory.join(identity::COMMAND_NAME))
}

/// Port of `status_without_payload` (`command.py:243`).
pub fn status_without_payload(command_path: &Path) -> Result<Value, String> {
    let exists = std::fs::symlink_metadata(py::fs_path(command_path)).is_ok();
    let mut map = Map::new();
    map.insert(
        "state".to_string(),
        Value::String(if exists { "foreign" } else { "absent" }.to_string()),
    );
    map.insert("kind".to_string(), Value::Null);
    map.insert(
        "path".to_string(),
        Value::String(py::py_path_string(command_path)),
    );
    Ok(Value::Object(map))
}

fn lexists(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path)).is_ok()
}

fn resolve_loose(path: &Path) -> PathBuf {
    let text = py::py_path_string(path);
    let candidate = PathBuf::from(&text);
    match std::fs::canonicalize(py::fs_path(&candidate)) {
        Ok(resolved) => resolved,
        Err(_) => {
            if let Ok(real) = std::fs::read_link(py::fs_path(&candidate)) {
                if real.is_absolute() {
                    real
                } else {
                    candidate.parent().unwrap_or(Path::new(".")).join(real)
                }
            } else {
                py::realpath(&candidate)
            }
        }
    }
}

fn classify(command_path: &Path, target: &Path) -> (String, String) {
    if !lexists(command_path) {
        return ("absent".to_string(), String::new());
    }
    let link = std::fs::symlink_metadata(py::fs_path(command_path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if link && resolve_loose(command_path) == resolve_loose(target) {
        return ("owned".to_string(), "symlink".to_string());
    }
    ("foreign".to_string(), String::new())
}

/// Port of `snapshot` (`command.py:49`).
pub fn snapshot(command_path: &Path, target: &Path) -> Result<Snapshot, String> {
    let (state, kind) = classify(command_path, target);
    if state == "foreign" {
        return Err(py::install_error(
            "command path is occupied by another owner",
        ));
    }
    if state == "absent" {
        return Ok(Snapshot {
            state: "absent".to_string(),
            path: py::py_path_string(command_path),
            target: py::py_path_string(target),
            kind: String::new(),
            device: 0,
            inode: 0,
        });
    }
    let metadata = match std::fs::symlink_metadata(py::fs_path(command_path)) {
        Ok(value) => value,
        Err(error) => return Err(digest::io_error_json(&error, command_path)),
    };
    Ok(Snapshot {
        state: "owned".to_string(),
        path: py::py_path_string(command_path),
        target: py::py_path_string(target),
        kind,
        device: std::os::unix::fs::MetadataExt::dev(&metadata) as i64,
        inode: std::os::unix::fs::MetadataExt::ino(&metadata) as i64,
    })
}

/// Port of `snapshot_bytes` (`command.py:76`).
pub fn snapshot_bytes(value: &Snapshot) -> Result<Vec<u8>, String> {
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

/// Port of `write_snapshot` (`command.py:67`).
pub fn write_snapshot(root: &Path, value: &Snapshot) -> Result<(), String> {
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

/// Port of `read_snapshot` (`command.py:91`).
pub fn read_snapshot(root: &Path, expected_sha256: Option<&str>) -> Result<Snapshot, String> {
    let value = owned_files::read_canonical_json(
        &root.join(SNAPSHOT_FILENAME),
        "command snapshot",
        expected_sha256,
    )?;
    let state = py::dict_get_or_null(&value, "state")?;
    let path = py::dict_get_or_null(&value, "path")?;
    let target = py::dict_get_or_null(&value, "target")?;
    let kind = py::dict_get_or_null(&value, "kind")?;
    let device = py::dict_get_or_null(&value, "device")?;
    let inode = py::dict_get_or_null(&value, "inode")?;
    let invalid = || py::install_error("command snapshot is invalid");
    let schema = py::dict_get_or_null(&value, "schema_version")?;
    let state_text = state.as_str().unwrap_or("");
    let path_text = path.as_str().unwrap_or("");
    let target_text = target.as_str().unwrap_or("");
    let kind_text = kind.as_str().unwrap_or("");
    let device_value = device.as_i64().unwrap_or(0);
    let inode_value = inode.as_i64().unwrap_or(0);
    if py::py_eq(&schema, &json!(SNAPSHOT_SCHEMA))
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
        || py_path_compare(&previous.path) != py::py_path_string(command_path)
        || !lexists(command_path)
    {
        return false;
    }
    let Ok(metadata) = std::fs::symlink_metadata(py::fs_path(command_path)) else {
        return false;
    };
    let (state, kind) = classify(command_path, Path::new(&previous.target));
    std::os::unix::fs::MetadataExt::dev(&metadata) as i64 == previous.device
        && std::os::unix::fs::MetadataExt::ino(&metadata) as i64 == previous.inode
        && state == "owned"
        && kind == previous.kind
}

fn py_path_compare(text: &str) -> String {
    py::py_path_string(Path::new(text))
}

fn remove_snapshot(command_path: &Path, previous: &Snapshot) -> Result<(), String> {
    if !matches_snapshot(command_path, Some(previous)) {
        return Err(py::install_error("command path changed ownership"));
    }
    std::fs::remove_file(py::fs_path(command_path))
        .map_err(|_| py::install_error("native command removal failed"))
}

fn discard_temporary(temporary: &Path) {
    let _ = std::fs::remove_file(py::fs_path(temporary));
}

fn restore_snapshot(command_path: &Path, target: &Path, previous: &Snapshot) -> Result<(), String> {
    if previous.kind != "symlink" {
        return Err(py::install_error("command snapshot kind is invalid"));
    }
    let parent = command_path.parent().unwrap_or(Path::new("."));
    let name = command_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = parent.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        py::uuid_hex32()
    ));
    let result = (|| -> Result<(), String> {
        std::fs::create_dir_all(py::fs_path(parent))
            .map_err(|_| py::install_error("native command restoration failed"))?;
        symlink(target, py::fs_path(&temporary))
            .map_err(|_| py::install_error("native command restoration failed"))?;
        std::fs::rename(py::fs_path(&temporary), py::fs_path(command_path))
            .map_err(|_| py::install_error("native command restoration failed"))?;
        Ok(())
    })();
    discard_temporary(&temporary);
    result
}

/// Port of `project` (`command.py:130`).
pub fn project(
    command_path: &Path,
    target: &Path,
    previous: Option<&Snapshot>,
) -> Result<(), String> {
    let target_meta = std::fs::symlink_metadata(py::fs_path(target));
    let target_ok = target_meta
        .as_ref()
        .map(|metadata| metadata.file_type().is_file())
        .unwrap_or(false);
    if !target_ok {
        return Err(py::install_error(
            "installed command target is not a regular file",
        ));
    }
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" && !matches_snapshot(command_path, previous) {
        return Err(py::install_error(
            "command path is occupied by another owner",
        ));
    }
    let previous_path = previous
        .map(|value| PathBuf::from(&value.path))
        .unwrap_or_else(|| command_path.to_path_buf());
    let owned_previous = previous.filter(|value| {
        py::py_path_string(&previous_path) != py::py_path_string(command_path)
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
            py::uuid_hex32()
        ));
    let mut removed_previous = false;
    let result = (|| -> Result<(), String> {
        if let Some(parent) = command_path.parent() {
            std::fs::create_dir_all(py::fs_path(parent))
                .map_err(|error| digest::io_error_json(&error, parent))?;
        }
        symlink(target, py::fs_path(&temporary))
            .map_err(|error| digest::io_error_json(&error, &temporary))?;
        if let Some(owned) = owned_previous {
            remove_snapshot(&previous_path, owned)?;
            removed_previous = true;
        }
        std::fs::rename(py::fs_path(&temporary), py::fs_path(command_path))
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
            return Err(py::install_error(format!(
                "native command projection failed: {detail}; restoring the previous command link also failed: {restore_error}"
            )));
        }
        return Err(py::install_error(format!(
            "native command projection failed: {detail}"
        )));
    }
    if classify(command_path, target).0 != "owned" {
        return Err(py::install_error(
            "native command projection ownership is unproved",
        ));
    }
    Ok(())
}

/// Port of `require_detachable` (`command.py:174`).
pub fn require_detachable(
    command_path: &Path,
    target: &Path,
    previous: &Snapshot,
) -> Result<String, String> {
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" && !matches_snapshot(command_path, Some(previous)) {
        return Err(py::install_error("command path changed ownership"));
    }
    Ok(state)
}

/// Port of `detach` (`command.py:182`).
pub fn detach(command_path: &Path, target: &Path, previous: &Snapshot) -> Result<(), String> {
    if require_detachable(command_path, target, previous)? == "absent" {
        return Ok(());
    }
    std::fs::remove_file(py::fs_path(command_path))
        .map_err(|_| py::install_error("native command removal failed"))
}

/// Port of `require_restorable` (`command.py:192`).
pub fn require_restorable(
    command_path: &Path,
    target: &Path,
    previous: &Snapshot,
) -> Result<(), String> {
    let previous_path = Path::new(&previous.path);
    if previous.state == "owned" && matches_snapshot(previous_path, Some(previous)) {
        return Ok(());
    }
    if classify(command_path, target).0 == "foreign" {
        return Err(py::install_error("command path changed ownership"));
    }
    Ok(())
}

/// Port of `restore` (`command.py:201`).
pub fn restore(command_path: &Path, target: &Path, previous: &Snapshot) -> Result<(), String> {
    require_restorable(command_path, target, previous)?;
    let previous_path = Path::new(&previous.path);
    if previous.state == "owned" && matches_snapshot(previous_path, Some(previous)) {
        return Ok(());
    }
    let (state, _kind) = classify(command_path, target);
    if state == "foreign" {
        return Err(py::install_error("command path changed ownership"));
    }
    if state == "owned" {
        std::fs::remove_file(py::fs_path(command_path))
            .map_err(|_| py::install_error("native command restoration failed"))?;
    }
    if previous.state == "owned" {
        restore_snapshot(previous_path, Path::new(&previous.target), previous)?;
    }
    Ok(())
}

/// Port of `remove` (`command.py:219`).
pub fn remove(command_path: &Path, target: &Path) -> Result<bool, String> {
    let (state, _kind) = classify(command_path, target);
    if state == "absent" {
        return Ok(false);
    }
    if state == "foreign" {
        return Err(py::install_error("command path changed ownership"));
    }
    std::fs::remove_file(py::fs_path(command_path))
        .map_err(|_| py::install_error("native command removal failed"))?;
    Ok(true)
}

/// Port of `status` (`command.py:233`).
pub fn status(command_path: &Path, target: &Path) -> Result<Value, String> {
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
        Value::String(py::py_path_string(command_path)),
    );
    Ok(Value::Object(map))
}

/// Port of `require_absent` (`command.py:255`).
pub fn require_absent(command_path: &Path) -> Result<(), String> {
    if lexists(command_path) {
        return Err(py::install_error("command path changed ownership"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_uses_xdg_bin_home_only_when_absolute() {
        assert_eq!(
            path("/home/alice", &json!({})).unwrap(),
            PathBuf::from("/home/alice/.local/bin/openai-responses-proxy-rust")
        );
        assert_eq!(
            path("/home/alice", &json!({"XDG_BIN_HOME": "/opt/bin"})).unwrap(),
            PathBuf::from("/opt/bin/openai-responses-proxy-rust")
        );
        assert_eq!(
            path("/home/alice", &json!({"XDG_BIN_HOME": "relative"})).unwrap_err(),
            "openai_responses_proxy_rust.errors.InstallError: XDG_BIN_HOME must be absolute"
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
