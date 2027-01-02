//! Owned payload disposal.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::Value;

use openai_responses_proxy_rust_serving::serving::digest;

use super::super::encoded;
use super::super::owned_files;

fn disposal_identity(root: &Path, target: &Path) -> Result<Vec<(u64, u64)>, std::io::Error> {
    use std::os::unix::fs::MetadataExt;
    let relative = target.strip_prefix(root).unwrap_or(target);
    let text = relative.to_string_lossy();
    let mut current = root.to_path_buf();
    let mut identities = Vec::new();
    let root_meta = std::fs::symlink_metadata(encoded::fs_path(&current))?;
    identities.push((root_meta.dev(), root_meta.ino()));
    let parts: Vec<&str> = text.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        current.push(part);
        let metadata = std::fs::symlink_metadata(encoded::fs_path(&current))?;
        identities.push((metadata.dev(), metadata.ino()));
    }
    let metadata = std::fs::symlink_metadata(encoded::fs_path(target))?;
    identities.push((metadata.dev(), metadata.ino()));
    Ok(identities)
}

fn disposal_failure(relative: &str, error: &std::io::Error) -> errors::ProductError {
    let detail = match error.raw_os_error() {
        Some(code) => format!(" (OS error {code})"),
        None => String::new(),
    };
    encoded::install_error(format!(
        "installed payload purge failed: {relative}{detail}"
    ))
}

fn remaining_paths(install: &Path) -> errors::Result<Vec<String>> {
    let Ok(_metadata) = std::fs::symlink_metadata(encoded::fs_path(install)) else {
        return Ok(Vec::new());
    };
    let link = std::fs::symlink_metadata(encoded::fs_path(install))
        .map(|value| value.file_type().is_symlink())
        .unwrap_or(false);
    let directory = std::fs::metadata(encoded::fs_path(install))
        .map(|value| value.is_dir())
        .unwrap_or(false);
    if link || !directory {
        return Err(encoded::install_error(
            "installed payload root is not a real directory",
        ));
    }
    let mut remaining = Vec::new();
    let mut stack = vec![install.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = match std::fs::read_dir(encoded::fs_path(&current)) {
            Ok(value) => value,
            Err(_) => {
                return Err(encoded::install_error(
                    "installed payload residue inventory failed",
                ));
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path
                .strip_prefix(install)
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_default();
            remaining.push(relative);
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                stack.push(path);
            }
        }
    }
    remaining.sort();
    if remaining.is_empty() && std::fs::remove_dir(encoded::fs_path(install)).is_err() {
        return Err(encoded::install_error(
            "empty installed payload root removal failed",
        ));
    }
    Ok(remaining)
}

/// Delete the listed owned files under `root`, returning a `$tuple` with the sorted remaining entries.
pub fn purge_owned_files(root: &Path, files: &Value) -> errors::Result<Value> {
    let Some(map) = encoded::dict_view(files) else {
        return Err(encoded::attribute_error(files, "items"));
    };
    let link = std::fs::symlink_metadata(encoded::fs_path(root))
        .map(|value| value.file_type().is_symlink())
        .unwrap_or(false);
    let exists = std::fs::symlink_metadata(encoded::fs_path(root)).is_ok();
    let directory = std::fs::metadata(encoded::fs_path(root))
        .map(|value| value.is_dir())
        .unwrap_or(false);
    if link || (exists && !directory) {
        return Err(encoded::install_error(
            "installed payload root is not a real directory",
        ));
    }
    let mut captured: Vec<(String, Vec<(u64, u64)>)> = Vec::new();
    for (relative, expected) in map {
        owned_files::remove_stale_temporaries(root, relative)?;
        let canonical =
            owned_files::canonical_relative(&Value::String(relative.clone()), "payload purge")?;
        let target_path = owned_files::path(root, &canonical);
        if std::fs::symlink_metadata(encoded::fs_path(&target_path)).is_err() {
            continue;
        }
        let target = owned_files::regular_file(root, relative, "installed payload purge")?;
        let before =
            disposal_identity(root, &target).map_err(|error| disposal_failure(relative, &error))?;
        let actual = digest::sha256_file(&target)?;
        let after =
            disposal_identity(root, &target).map_err(|error| disposal_failure(relative, &error))?;
        if !encoded::value_eq(&Value::String(actual), expected) || after != before {
            return Err(encoded::install_error(format!(
                "installed payload purge identity changed: {relative}"
            )));
        }
        captured.push((relative.clone(), before));
    }
    let mut order: Vec<&String> = map.keys().collect();
    order.sort_by(|left, right| {
        let left_depth = left.split('/').count();
        let right_depth = right.split('/').count();
        right_depth.cmp(&left_depth).then_with(|| left.cmp(right))
    });
    for relative in order {
        let present =
            std::fs::symlink_metadata(encoded::fs_path(&owned_files::path(root, relative))).is_ok();
        if !present {
            continue;
        }
        let identity = captured
            .iter()
            .find(|(name, _)| name == relative)
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        let target = owned_files::regular_file(root, relative, "installed payload purge")?;
        let before =
            disposal_identity(root, &target).map_err(|error| disposal_failure(relative, &error))?;
        let content = owned_files::read_bytes(&target, root, "installed payload purge")?;
        let after =
            disposal_identity(root, &target).map_err(|error| disposal_failure(relative, &error))?;
        let expected = map.get(relative).cloned().unwrap_or(Value::Null);
        let digest_value = {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(&content);
            format!("{:x}", hasher.finalize())
        };
        if before != identity
            || after != identity
            || !encoded::value_eq(&Value::String(digest_value), &expected)
        {
            return Err(encoded::install_error(format!(
                "installed payload purge identity changed: {relative}"
            )));
        }
        std::fs::remove_file(encoded::fs_path(&target))
            .map_err(|error| disposal_failure(relative, &error))?;
    }
    let owned: Vec<String> = map.keys().cloned().collect();
    owned_files::remove_empty_owned_directories(root, &owned)?;
    let residual: Vec<String> = map
        .keys()
        .filter(|relative| {
            std::fs::symlink_metadata(encoded::fs_path(&owned_files::path(root, relative))).is_ok()
        })
        .cloned()
        .collect();
    if !residual.is_empty() {
        return Err(encoded::install_error(format!(
            "installed payload remains after purge: {}",
            residual.join(", ")
        )));
    }
    let remaining = remaining_paths(root)?;
    Ok(
        openai_responses_proxy_rust_runtime::json_value::tuple_value(
            remaining.into_iter().map(Value::String).collect(),
        ),
    )
}
