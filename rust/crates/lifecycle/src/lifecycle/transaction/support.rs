//! Shared transaction guards and control-root checks.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::Value;

use super::super::{context::InstallationContext, encoded, records};

pub(super) fn install_error(message: impl Into<String>) -> errors::ProductError {
    errors::plain(message)
}

pub(super) fn exists_or_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path)).is_ok()
}

pub(super) fn empty_or_absent_control_root(root: &Path) -> errors::Result<bool> {
    if !exists_or_symlink(root) {
        return Ok(true);
    }
    let linked = std::fs::symlink_metadata(encoded::fs_path(root))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    let directory = std::fs::metadata(encoded::fs_path(root))
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false);
    if linked || !directory {
        return Ok(false);
    }
    Ok(std::fs::read_dir(encoded::fs_path(root))
        .map_err(|_| install_error("installed payload root is unreadable"))?
        .next()
        .is_none())
}

pub(super) fn require_no_transaction(ctx: &InstallationContext) -> errors::Result<()> {
    if let Some(state) = records::status(ctx)? {
        return if state.get("state").and_then(Value::as_str) == Some("invalid") {
            Err(install_error(
                "payload transaction evidence is invalid; preserve it for diagnosis",
            ))
        } else {
            Err(install_error("complete payload recovery before installing"))
        };
    }
    Ok(())
}
