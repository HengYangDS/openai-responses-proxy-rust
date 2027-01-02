//! Immutable payload generations selected from one stable control root.

use openai_responses_proxy_rust_runtime::errors;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::{digest, identity, inventory};

use super::context::{InstallationContext, RuntimeContext};
use super::encoded;
use super::owned_files;
use super::projection;

/// The payload selector file name.
pub const SELECTOR_FILENAME: &str = identity::PAYLOAD_SELECTOR_FILENAME;
/// The payload selector schema version.
pub const SELECTOR_SCHEMA: i64 = identity::PAYLOAD_SELECTOR_SCHEMA;
/// The directory name holding payload generations.
pub const GENERATIONS_DIRNAME: &str = identity::PAYLOAD_GENERATIONS_DIRNAME;
/// The install error message when no payload generation is selected.
pub const NO_SELECTION: &str = "no payload generation is selected";

/// The selected payload generation pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The active generation name.
    pub active: String,
    /// The previous generation name, if any.
    pub predecessor: Option<String>,
}

fn require_name(generation: &str) -> errors::Result<()> {
    if identity::is_payload_generation_name_text(generation) {
        Ok(())
    } else {
        Err(encoded::install_error(
            "payload generation identity is invalid",
        ))
    }
}

/// The payload generations directory under the install root.
#[must_use]
pub fn root(ctx: &InstallationContext) -> PathBuf {
    Path::new(&ctx.install_dir).join(GENERATIONS_DIRNAME)
}

/// The path of one generation, validating its name.
pub fn path(ctx: &InstallationContext, generation: &str) -> errors::Result<PathBuf> {
    require_name(generation)?;
    Ok(root(ctx).join(generation))
}

/// The payload selector file path under the install root.
#[must_use]
pub fn selector_path(ctx: &InstallationContext) -> PathBuf {
    Path::new(&ctx.install_dir).join(SELECTOR_FILENAME)
}

/// The runtime context for one generation's installed executable.
pub fn context(ctx: &InstallationContext, generation: &str) -> errors::Result<RuntimeContext> {
    let executable = inventory::installed_executable(&path(ctx, generation)?.to_string_lossy());
    Ok(ctx.for_executable(executable))
}

fn exists_or_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path)).is_ok()
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

fn is_dir(path: &Path) -> bool {
    std::fs::metadata(encoded::fs_path(path))
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

fn is_file(path: &Path) -> bool {
    std::fs::metadata(encoded::fs_path(path))
        .map(|metadata| metadata.is_file())
        .unwrap_or(false)
}

/// Read and validate the payload selector and its selected generation directories.
pub fn read(ctx: &InstallationContext) -> errors::Result<Option<Selection>> {
    let selector = selector_path(ctx);
    if !exists_or_symlink(&selector) {
        return Ok(None);
    }
    if is_symlink(&selector) || !is_file(&selector) {
        return Err(encoded::install_error(
            "payload generation selector is invalid",
        ));
    }
    let selection = identity::read_payload_selection(&selector)
        .map_err(|_| encoded::install_error("payload generation selector is invalid"))?;
    for generation in [
        Some(selection.active.as_str()),
        selection.predecessor.as_deref(),
    ] {
        let Some(generation) = generation else {
            continue;
        };
        let selected = path(ctx, generation)?;
        if is_symlink(&selected) || !is_dir(&selected) {
            return Err(encoded::install_error(
                "selected payload generation is unavailable or invalid",
            ));
        }
    }
    Ok(Some(Selection {
        active: selection.active,
        predecessor: selection.predecessor,
    }))
}

/// The runtime context of the active generation, or `None` when none is selected.
pub fn selected_context(ctx: &InstallationContext) -> errors::Result<Option<RuntimeContext>> {
    match read(ctx)? {
        None => Ok(None),
        Some(selection) => Ok(Some(context(ctx, &selection.active)?)),
    }
}

/// The runtime context of the active generation, or [`NO_SELECTION`] when none is selected.
pub fn require_selected_context(ctx: &InstallationContext) -> errors::Result<RuntimeContext> {
    selected_context(ctx)?.ok_or_else(|| encoded::install_error(NO_SELECTION))
}

/// Runtime contexts for every generation directory in the payload store.
pub fn owned_contexts(ctx: &InstallationContext) -> errors::Result<Vec<RuntimeContext>> {
    let generations = root(ctx);
    if !exists_or_symlink(&generations) {
        return Ok(Vec::new());
    }
    if is_symlink(&generations) || !is_dir(&generations) {
        return Err(encoded::install_error(
            "payload generation store is unavailable or invalid",
        ));
    }
    let entries = std::fs::read_dir(encoded::fs_path(&generations))
        .map_err(|_| encoded::install_error("payload generation store is unreadable"))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    let mut contexts = Vec::new();
    for name in names {
        require_name(&name)?;
        let entry = generations.join(&name);
        if is_symlink(&entry) || !is_dir(&entry) {
            return Err(encoded::install_error(
                "payload generation store is invalid",
            ));
        }
        contexts.push(context(ctx, &name)?);
    }
    Ok(contexts)
}

fn require_generation(
    ctx: &InstallationContext,
    generation: &str,
    role: &str,
) -> errors::Result<()> {
    let selected = path(ctx, generation)?;
    if is_symlink(&selected) || !is_dir(&selected) {
        return Err(encoded::install_error(format!(
            "{role} payload generation is unavailable or invalid"
        )));
    }
    let projected = context(ctx, generation)?;
    if identity::committed_payload(Path::new(&projected.executable)).is_none() {
        return Err(encoded::install_error(format!(
            "{role} payload generation identity is invalid"
        )));
    }
    Ok(())
}

/// Write the selector for `active` and an optional distinct `predecessor`.
pub fn select(
    ctx: &InstallationContext,
    active: &str,
    predecessor: Option<&str>,
) -> errors::Result<()> {
    require_generation(ctx, active, "active")?;
    if let Some(predecessor) = predecessor {
        require_generation(ctx, predecessor, "predecessor")?;
        if predecessor == active {
            return Err(encoded::install_error(
                "payload generation selector is invalid",
            ));
        }
    }
    let value = json!({
        "schema_version": SELECTOR_SCHEMA,
        "active": active,
        "predecessor": predecessor,
    });
    owned_files::write_bytes(
        &selector_path(ctx),
        &digest::canonical_json(value)?,
        0o600,
        Some(Path::new(&ctx.install_dir)),
    )
}

/// Remove the payload selector file if present.
pub fn clear(ctx: &InstallationContext) -> errors::Result<()> {
    let selector = selector_path(ctx);
    if is_symlink(&selector) {
        return Err(encoded::install_error(
            "payload generation selector is a symbolic link",
        ));
    }
    match std::fs::remove_file(encoded::fs_path(&selector)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(encoded::install_error(
            "payload generation selector removal failed",
        )),
    }
}

fn remaining_from_purge(value: &Value) -> Vec<String> {
    openai_responses_proxy_rust_runtime::json_value::tuple_items(value)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Remove an unselected generation, purging only the files listed in `files`.
pub fn remove(ctx: &InstallationContext, generation: &str, files: &Value) -> errors::Result<()> {
    let selection = read(ctx)?;
    if let Some(selection) = &selection
        && (generation == selection.active || selection.predecessor.as_deref() == Some(generation))
    {
        return Err(encoded::install_error(
            "selected payload generation cannot be removed",
        ));
    }
    let target = path(ctx, generation)?;
    let generations = root(ctx);
    if is_symlink(&generations) || (exists_or_symlink(&generations) && !is_dir(&generations)) {
        return Err(encoded::install_error(
            "payload generation store is unavailable or invalid",
        ));
    }
    if is_symlink(&target) {
        return Err(encoded::install_error(
            "payload generation is a symbolic link",
        ));
    }
    if exists_or_symlink(&target) {
        if !is_dir(&target) {
            return Err(encoded::install_error("payload generation is invalid"));
        }
        let remaining = projection::purge_owned_files(&target, files)?;
        let remaining = remaining_from_purge(&remaining);
        if !remaining.is_empty() {
            return Err(encoded::install_error(format!(
                "unknown generation content remains: {}",
                remaining.join(", ")
            )));
        }
    }
    if is_dir(&generations) {
        let empty = std::fs::read_dir(encoded::fs_path(&generations))
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if empty && std::fs::remove_dir(encoded::fs_path(&generations)).is_err() {
            return Err(encoded::install_error(
                "empty payload generation store removal failed",
            ));
        }
    }
    Ok(())
}

/// Expected digests for files in generations other than active and predecessor, keyed by `generations/<name>/<relative>`.
pub fn disposal_files(ctx: &InstallationContext, selection: &Selection) -> errors::Result<Value> {
    let mut keep = vec![selection.active.clone()];
    if let Some(predecessor) = &selection.predecessor {
        keep.push(predecessor.clone());
    }
    let mut result = Map::new();
    for selected in owned_contexts(ctx)? {
        let payload_dir = PathBuf::from(selected.payload_dir());
        let name = payload_dir
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        if keep.contains(&name) {
            continue;
        }
        if let Some(Value::Object(files)) = Some(projection::owned_payload_files(&selected)?) {
            for (relative, expected) in files {
                result.insert(format!("{GENERATIONS_DIRNAME}/{name}/{relative}"), expected);
            }
        }
    }
    Ok(Value::Object(result))
}

/// Remove generations outside active and predecessor, checking each file against `files`.
pub fn prune(
    ctx: &InstallationContext,
    selection: &Selection,
    files: &Value,
) -> errors::Result<()> {
    let generations = root(ctx);
    if is_symlink(&generations) || !is_dir(&generations) {
        return Err(encoded::install_error(
            "payload generation store is unavailable or invalid",
        ));
    }
    let mut keep: Vec<String> = vec![selection.active.clone()];
    if let Some(predecessor) = &selection.predecessor {
        keep.push(predecessor.clone());
    }
    let mut discarded: Map<String, Value> = Map::new();
    let Some(map) = encoded::dict_view(files) else {
        return Err(encoded::attribute_error(files, "items"));
    };
    for (relative, expected) in map {
        let (root_name, rest) = relative.split_once('/').unwrap_or(("", ""));
        let (generation_name, member) = rest.split_once('/').unwrap_or(("", ""));
        if member.is_empty()
            || root_name != GENERATIONS_DIRNAME
            || keep.iter().any(|name| name == generation_name)
        {
            return Err(encoded::install_error(
                "payload generation disposal inventory is invalid",
            ));
        }
        require_name(generation_name)?;
        let mut group = discarded
            .get(generation_name)
            .and_then(encoded::dict_view)
            .cloned()
            .unwrap_or_default();
        group.insert(member.to_string(), expected.clone());
        discarded.insert(generation_name.to_string(), Value::Object(group));
    }
    let entries = std::fs::read_dir(encoded::fs_path(&generations))
        .map_err(|_| encoded::install_error("payload generation store is unreadable"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_symlink(&entry.path()) || !is_dir(&entry.path()) {
            return Err(encoded::install_error(
                "payload generation store is invalid",
            ));
        }
        if !keep.contains(&name) && !discarded.contains_key(&name) {
            return Err(encoded::install_error("unknown generation content remains"));
        }
    }
    let mut names: Vec<String> = discarded.keys().cloned().collect();
    names.sort();
    for name in names {
        let members = discarded.get(&name).cloned().unwrap_or(Value::Null);
        remove(ctx, &name, &members)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_names_must_be_payload_generation_names() {
        assert!(require_name(&"a".repeat(32)).is_ok());
        assert_eq!(
            path(
                &InstallationContext {
                    install_dir: "/opt/control".to_string(),
                    command: "/bin/cmd".to_string(),
                    log_dir: "/var/log".to_string(),
                    user_home: "/home/alice".to_string(),
                    port: 8792,
                    proxy_log_max_bytes: 1,
                    proxy_log_backup_count: 0,
                    watchdog_log_max_bytes: 1,
                    watchdog_log_backup_count: 0,
                    upstream_timeout: 1.0,
                    upstream_read_timeout: 1.0,
                    request_body_max_bytes: 1,
                    request_body_timeout: 1.0,
                    sse_buffer_max_bytes: 1,
                    catalog_timeout: 1.0,
                    catalog_max_bytes: 1,
                    watchdog_interval: 1.0,
                    watchdog_max_backoff: 1.0,
                    response_failed_compaction_budget: 1,
                    response_failed_max_stages: 1,
                },
                "not-a-generation"
            )
            .unwrap_err(),
            "InstallError: payload generation identity is invalid"
        );
    }
}
