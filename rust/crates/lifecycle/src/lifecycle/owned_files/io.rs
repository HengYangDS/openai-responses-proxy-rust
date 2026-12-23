//! File I/O helpers for owned payload bytes, ported from `owned_files.py`.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde_json::Value;

use openai_responses_proxy_rust_runtime::json_value;
use openai_responses_proxy_rust_serving::serving::digest;

use super::super::py;
use super::canonical_relative;

pub(super) fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

pub(super) fn is_dir(path: &Path) -> bool {
    std::fs::metadata(py::fs_path(path))
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

pub(super) fn is_file(path: &Path) -> bool {
    std::fs::metadata(py::fs_path(path))
        .map(|metadata| metadata.is_file())
        .unwrap_or(false)
}

pub(super) fn lexists(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path)).is_ok()
}

pub(super) fn python_relative_to(root: &Path, value: &str) -> String {
    let _ = root;
    let path = Path::new(value);
    py::py_path_string(path)
}

/// Port of `regular_file` (`owned_files.py:70`).
pub fn regular_file(root: &Path, relative: &str, label: &str) -> Result<PathBuf, String> {
    let relative = canonical_relative(&Value::String(relative.to_string()), label)?;
    if is_symlink(root) || !is_dir(root) {
        return Err(py::install_error(format!(
            "{label} root is not a real directory"
        )));
    }
    let parts: Vec<&str> = relative.split('/').collect();
    let mut current = root.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        current.push(part);
        let metadata = match std::fs::symlink_metadata(py::fs_path(&current)) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(py::install_error(format!(
                    "{label} file is unavailable: {relative}"
                )));
            }
            Err(_) => {
                return Err(py::install_error(format!(
                    "{label} path is unavailable: {relative}"
                )));
            }
        };
        if metadata.file_type().is_symlink() {
            return Err(py::install_error(format!(
                "{label} path has a symlink ancestor: {relative}"
            )));
        }
        if !metadata.is_dir() {
            return Err(py::install_error(format!(
                "{label} path ancestor is not a directory: {relative}"
            )));
        }
    }
    let target = current.join(parts[parts.len() - 1]);
    let metadata = match std::fs::symlink_metadata(py::fs_path(&target)) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(py::install_error(format!(
                "{label} file is unavailable: {relative}"
            )));
        }
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} path is unavailable: {relative}"
            )));
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(py::install_error(format!(
            "{label} path is a symlink: {relative}"
        )));
    }
    if !metadata.is_file() {
        return Err(py::install_error(format!(
            "{label} path is not a regular file: {relative}"
        )));
    }
    Ok(target)
}

fn relative_under(target: &Path, root: &Path) -> Option<PathBuf> {
    if root == Path::new(".") && !target.is_absolute() {
        let normalized = py::py_path_string(target);
        if normalized == "." {
            return None;
        }
        return Some(PathBuf::from(normalized));
    }
    target.strip_prefix(root).ok().map(Path::to_path_buf)
}

fn relative_text(target: &Path, root: &Path) -> Option<String> {
    relative_under(target, root).map(|value| py::py_path_string(&value))
}

/// Port of `read_bytes` (`owned_files.py:98`).
pub fn read_bytes(target: &Path, root: &Path, label: &str) -> Result<Vec<u8>, String> {
    let Some(relative) = relative_text(target, root) else {
        return Err(format!(
            "ValueError: '{}' is not in the subpath of '{}'",
            py::py_path_string(target),
            py::py_path_string(root)
        ));
    };
    let target = regular_file(root, &relative, label)?;
    let expected = match std::fs::symlink_metadata(py::fs_path(&target)) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} file is unavailable or changed"
            )));
        }
    };
    let mut file = match std::fs::File::open(py::fs_path(&target)) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} file is unavailable or changed"
            )));
        }
    };
    let observed = match file.metadata() {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} file is unavailable or changed"
            )));
        }
    };
    if !observed.is_file() || (observed.dev(), observed.ino()) != (expected.dev(), expected.ino()) {
        return Err(py::install_error(format!("{label} file identity changed")));
    }
    let mut content = Vec::new();
    if file.read_to_end(&mut content).is_err() {
        return Err(py::install_error(format!(
            "{label} file is unavailable or changed"
        )));
    }
    let current = regular_file(root, &relative, label).and_then(|value| {
        std::fs::symlink_metadata(py::fs_path(&value))
            .map_err(|_| py::install_error(format!("{label} file is unavailable or changed")))
    })?;
    if (current.dev(), current.ino()) != (observed.dev(), observed.ino()) {
        return Err(py::install_error(format!("{label} file identity changed")));
    }
    Ok(content)
}

fn real_parent(target: &Path, root: &Path) -> Result<(), String> {
    if is_symlink(root) {
        return Err(py::install_error("installed payload root is a symlink"));
    }
    if let Err(error) = std::fs::create_dir_all(py::fs_path(root)) {
        return Err(py::install_error(format!(
            "installed payload root is unavailable{}",
            os_detail(&error)
        )));
    }
    if is_symlink(root) || !is_dir(root) {
        return Err(py::install_error(
            "installed payload root is not a real directory",
        ));
    }
    let Some(relative) = relative_under(target, root) else {
        return Err(py::install_error("owned path escapes its root"));
    };
    let relative_text = py::py_path_string(&relative);
    let parts: Vec<&str> = relative_text.split('/').collect();
    let mut current = root.to_path_buf();
    for part in &parts[..parts.len().saturating_sub(1)] {
        current.push(part);
        let metadata = match std::fs::symlink_metadata(py::fs_path(&current)) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Err(create_error) = std::fs::create_dir(py::fs_path(&current)) {
                    return Err(py::install_error(format!(
                        "owned path ancestor is unavailable: {relative_text}{}",
                        os_detail(&create_error)
                    )));
                }
                match std::fs::symlink_metadata(py::fs_path(&current)) {
                    Ok(value) => value,
                    Err(_) => {
                        return Err(py::install_error(format!(
                            "owned path ancestor is unavailable: {relative_text}"
                        )));
                    }
                }
            }
            Err(create_error) => {
                return Err(py::install_error(format!(
                    "owned path ancestor is unavailable: {relative_text}{}",
                    os_detail(&create_error)
                )));
            }
        };
        if metadata.file_type().is_symlink() {
            return Err(py::install_error(format!(
                "owned path has a symlink ancestor: {relative_text}"
            )));
        }
        if !metadata.is_dir() {
            return Err(py::install_error(format!(
                "owned path ancestor is not a directory: {relative_text}"
            )));
        }
    }
    Ok(())
}

fn os_detail(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!(" (OS error {code})"),
        None => String::new(),
    }
}

/// Port of `write_bytes` (`owned_files.py:123`).
pub fn write_bytes(
    target: &Path,
    content: &[u8],
    mode: u32,
    root: Option<&Path>,
) -> Result<(), String> {
    let parent_owned = target.parent().map(Path::to_path_buf);
    let fallback = match parent_owned {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => PathBuf::from("."),
    };
    let root = root.map(Path::to_path_buf).unwrap_or(fallback);
    real_parent(target, &root)?;
    let relative = relative_text(target, &root).unwrap_or_else(|| py::py_path_string(target));
    if is_symlink(target) || (lexists(target) && !is_file(target)) {
        return Err(py::install_error(format!(
            "owned path is not a regular file: {relative}"
        )));
    }
    remove_stale_temporaries(&root, &relative)?;
    let name = target
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let directory = target.parent().unwrap_or(Path::new("."));
    let temporary = directory.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        py::uuid_hex32()
    ));
    let result = (|| -> Result<(), String> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true).mode(mode);
        let mut file = options.open(py::fs_path(&temporary)).map_err(|error| {
            py::install_error(format!(
                "owned file could not be written: {relative}{}",
                os_detail(&error)
            ))
        })?;
        file.write_all(content).map_err(|error| {
            py::install_error(format!(
                "owned file could not be written: {relative}{}",
                os_detail(&error)
            ))
        })?;
        file.flush().map_err(|error| {
            py::install_error(format!(
                "owned file could not be written: {relative}{}",
                os_detail(&error)
            ))
        })?;
        file.sync_all().map_err(|error| {
            py::install_error(format!(
                "owned file could not be written: {relative}{}",
                os_detail(&error)
            ))
        })?;
        real_parent(target, &root)?;
        if is_symlink(target) || (lexists(target) && !is_file(target)) {
            return Err(py::install_error(format!(
                "owned path changed type: {relative}"
            )));
        }
        std::fs::rename(py::fs_path(&temporary), py::fs_path(target)).map_err(|error| {
            py::install_error(format!(
                "owned file could not be written: {relative}{}",
                os_detail(&error)
            ))
        })?;
        Ok(())
    })();
    let _ = std::fs::remove_file(py::fs_path(&temporary));
    result
}

pub(super) fn temporary_parts(name: &str) -> Option<(&str, i64)> {
    if !name.starts_with('.') {
        return None;
    }
    let mut found = None;
    let bytes = name.as_bytes();
    let mut index = 0;
    while index + 5 <= bytes.len() {
        if &bytes[index..index + 5] == b".tmp-" {
            let rest = &name[index + 5..];
            if let Some((pid_part, hex_part)) = rest.split_once('-')
                && index > 0
                && !pid_part.is_empty()
                && pid_part.as_bytes()[0] != b'0'
                && pid_part.bytes().all(|byte| byte.is_ascii_digit())
                && hex_part.len() == 32
                && hex_part
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                && let Ok(pid) = pid_part.parse::<i64>()
            {
                found = Some((&name[1..index], pid));
            }
        }
        index += 1;
    }
    found
}

fn pid_exists(pid: i64) -> bool {
    if pid > 2_147_483_647 {
        return false;
    }
    let proc_root = Path::new("/proc");
    if proc_root.is_dir() {
        return proc_root.join(pid.to_string()).exists();
    }
    true
}

/// Port of `stale_temporary_target` (`owned_files.py:178`).
pub fn stale_temporary_target(entry: &Path) -> Option<String> {
    let name = entry.file_name()?.to_string_lossy();
    let (target, pid) = temporary_parts(&name)?;
    let metadata = std::fs::symlink_metadata(py::fs_path(entry)).ok()?;
    if !metadata.file_type().is_file() {
        return None;
    }
    if pid_exists(pid) {
        return None;
    }
    Some(target.to_string())
}

/// Port of `remove_stale_temporaries` (`owned_files.py:152`).
pub fn remove_stale_temporaries(root: &Path, relative: &str) -> Result<(), String> {
    let relative = canonical_relative(&Value::String(relative.to_string()), "owned file")?;
    let parts: Vec<&str> = relative.split('/').collect();
    let mut directory = root.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        directory.push(part);
        let Ok(metadata) = std::fs::symlink_metadata(py::fs_path(&directory)) else {
            return Ok(());
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Ok(());
        }
    }
    let entries = match std::fs::read_dir(py::fs_path(&directory)) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(py::install_error(format!(
                "stale temporary file could not be removed: {relative}{}",
                os_detail(&error)
            )));
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        if stale_temporary_target(&entry.path()).as_deref() == Some(parts[parts.len() - 1]) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

/// Port of `read_json_object` (`owned_files.py:201`).
pub fn read_json_object(target: &Path, label: &str) -> Result<Value, String> {
    let content = match std::fs::read_to_string(py::fs_path(target)) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} is unavailable or invalid"
            )));
        }
    };
    let value: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} is unavailable or invalid"
            )));
        }
    };
    let is_object = json_value::is_json_object(value.clone())
        .ok()
        .and_then(|flag| flag.as_bool())
        .unwrap_or(false);
    if !is_object {
        return Err(py::install_error(format!(
            "{label} is not a JSON object with finite values and string keys"
        )));
    }
    Ok(value)
}

/// Port of `read_canonical_json` (`owned_files.py:214`).
pub fn read_canonical_json(
    target: &Path,
    label: &str,
    expected_sha256: Option<&str>,
) -> Result<Value, String> {
    let parent = match target.parent() {
        Some(path) if !path.as_os_str().is_empty() => path.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let content = match read_bytes(target, &parent, label) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} is unavailable or invalid"
            )));
        }
    };
    if let Some(expected) = expected_sha256 {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&content);
        let actual = format!("{:x}", hasher.finalize());
        if actual != expected {
            return Err(py::install_error(format!("{label} identity changed")));
        }
    }
    let text = match String::from_utf8(content.clone()) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} is unavailable or invalid"
            )));
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => {
            return Err(py::install_error(format!(
                "{label} is unavailable or invalid"
            )));
        }
    };
    let is_object = json_value::is_json_object(value.clone())
        .ok()
        .and_then(|flag| flag.as_bool())
        .unwrap_or(false);
    if !is_object {
        return Err(py::install_error(format!("{label} is not canonical JSON")));
    }
    let canonical = digest::canonical_json(value.clone()).ok();
    if canonical.as_deref() != Some(content.as_slice()) {
        return Err(py::install_error(format!("{label} is not canonical JSON")));
    }
    Ok(value)
}
