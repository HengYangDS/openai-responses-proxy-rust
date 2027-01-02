//! Symlink-safe paths, file I/O, and inventories for owned payload bytes.

use openai_responses_proxy_rust_runtime::errors;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use openai_responses_proxy_rust_serving::serving::inventory;

use super::encoded;

mod io;
use self::io::{is_dir, is_symlink, lexists, relative_to_text};
pub use self::io::{
    read_bytes, read_canonical_json, read_json_object, regular_file, remove_stale_temporaries,
    stale_temporary_target, write_bytes,
};

/// Installed payload metadata files owned outside the serving file map.
pub const OWNED_PAYLOAD_METADATA: [&str; 3] = [
    inventory::MANIFEST_FILENAME,
    inventory::RELEASE_RECEIPT_FILENAME,
    inventory::RUNTIME_CONFIG_FILENAME,
];

/// Validate a canonical relative path: no absolute prefix, empty, `.` or `..` segments, backslash, NUL or trailing slash.
pub fn canonical_relative(value: &Value, label: &str) -> errors::Result<String> {
    let Value::String(text) = value else {
        return Err(encoded::install_error(format!(
            "{label} path must be a non-empty string"
        )));
    };
    if text.is_empty() {
        return Err(encoded::install_error(format!(
            "{label} path must be a non-empty string"
        )));
    }
    let bytes = text.as_bytes();
    let has_windows_drive = bytes.len() >= 2 && bytes[1] == b':';
    if text.starts_with('/')
        || has_windows_drive
        || text.starts_with("//")
        || relative_to_text(Path::new("."), text) != encoded::path_string(Path::new(text))
        || text.ends_with('/')
        || text.contains('\\')
        || text.contains('\0')
        || text
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(encoded::install_error(format!(
            "{label} path is not canonical: {}",
            repr_text(text)
        )));
    }
    Ok(text.clone())
}

fn repr_text(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') {
        format!("\"{text}\"")
    } else {
        format!("'{text}'")
    }
}

/// The manifest `files` keys as a sorted `$set` of canonical relative paths.
pub fn declared_files(manifest: &Value) -> errors::Result<Value> {
    let files = encoded::dict_get(manifest, "files")?.unwrap_or(Value::Null);
    let Some(map) = encoded::dict_view(&files) else {
        return Err(encoded::install_error(
            "installed payload manifest file set is invalid",
        ));
    };
    if map.is_empty() {
        return Err(encoded::install_error(
            "installed payload manifest file set is invalid",
        ));
    }
    let mut paths = Vec::with_capacity(map.len());
    for key in map.keys() {
        paths.push(canonical_relative(
            &Value::String(key.clone()),
            "installed payload",
        )?);
    }
    paths.sort();
    Ok(json!({"$set": paths}))
}

/// The installed manifest's files plus owned metadata as a sorted `$set`.
pub fn current_inventory(root: &Path) -> errors::Result<Value> {
    let manifest = read_json_object(
        &root.join(inventory::MANIFEST_FILENAME),
        "installed payload manifest",
    )?;
    let declared = declared_files(&manifest)?;
    let mut names: Vec<String> = declared
        .get("$set")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    for name in OWNED_PAYLOAD_METADATA {
        if !names.iter().any(|item| item == name) {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(json!({"$set": names}))
}

/// Join `root` with slash-separated `relative`.
#[must_use]
pub fn path(root: &Path, relative: &str) -> PathBuf {
    let mut result = root.to_path_buf();
    for part in relative.split('/') {
        if !part.is_empty() {
            result.push(part);
        }
    }
    result
}

/// Remove parent directories of `owned` files that are empty, from deepest up.
pub fn remove_empty_owned_directories(install: &Path, owned: &[String]) -> errors::Result<()> {
    let mut directories: Vec<String> = Vec::new();
    for relative in owned {
        let parts: Vec<&str> = relative.split('/').collect();
        for end in 1..parts.len() {
            let parent = parts[..end].join("/");
            if !directories.contains(&parent) {
                directories.push(parent);
            }
        }
    }
    directories.sort_by_key(|value| std::cmp::Reverse(value.split('/').count()));
    for relative in directories {
        let directory = path(install, &relative);
        if is_symlink(&directory) || !lexists(&directory) {
            continue;
        }
        if is_dir(&directory) {
            let _ = std::fs::remove_dir(encoded::fs_path(&directory));
        } else {
            return Err(encoded::install_error(format!(
                "installed payload directory changed type: {relative}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::io::temporary_parts;
    use super::*;

    #[test]
    fn canonical_relative_accepts_only_canonical_paths() {
        assert_eq!(canonical_relative(&json!("bin/a"), "L").unwrap(), "bin/a");
        assert_eq!(
            canonical_relative(&json!("a//b"), "L").unwrap_err(),
            "InstallError: L path is not canonical: 'a//b'"
        );
        assert_eq!(
            canonical_relative(&json!(null), "L").unwrap_err(),
            "InstallError: L path must be a non-empty string"
        );
    }

    #[test]
    fn temporary_parts_matches_only_killed_write_names() {
        let name = ".payload.tmp-123-0123456789abcdef0123456789abcdef";
        let (target, pid) = temporary_parts(name).unwrap();
        assert_eq!((target, pid), ("payload", 123));
        assert!(temporary_parts(".payload.tmp-0-0123456789abcdef0123456789abcdef").is_none());
        assert!(temporary_parts("payload.tmp-1-0123456789abcdef0123456789abcdef").is_none());
    }

    #[test]
    fn current_inventory_unions_manifest_files_with_owned_metadata() {
        let root =
            std::env::temp_dir().join(format!("lifecycle-owned-files-{}", encoded::uuid_hex32()));
        std::fs::create_dir_all(&root).unwrap();
        let manifest = json!({"files": {"bin/a": "sha"}});
        std::fs::write(
            root.join(inventory::MANIFEST_FILENAME),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let inventory_value = current_inventory(&root).unwrap();
        let names = inventory_value
            .get("$set")
            .and_then(Value::as_array)
            .unwrap();
        let mut expected: Vec<String> = OWNED_PAYLOAD_METADATA
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        expected.push("bin/a".to_string());
        expected.sort();
        let mut actual: Vec<String> = names
            .iter()
            .map(|value| value.as_str().unwrap().to_string())
            .collect();
        actual.sort();
        assert_eq!(actual, expected);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
