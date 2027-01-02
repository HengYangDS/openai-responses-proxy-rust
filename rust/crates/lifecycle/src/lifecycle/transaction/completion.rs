//! Transaction terminal effects and exact disposal.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::{digest, inventory};

use super::super::{
    command, context::InstallationContext, encoded, generation, owned_files, projection, records,
};

fn journal_state(journal: &Value) -> errors::Result<String> {
    match encoded::dict_get(journal, "state")? {
        Some(Value::String(state)) => Ok(state),
        _ => Err(encoded::install_error(
            "payload transaction journal is invalid",
        )),
    }
}

fn journal_text(journal: &Value, field: &str) -> errors::Result<String> {
    match encoded::dict_get(journal, field)? {
        Some(Value::String(value)) => Ok(value),
        _ => Err(encoded::install_error(
            "payload transaction journal is invalid",
        )),
    }
}

fn journal_optional_text(journal: &Value, field: &str) -> errors::Result<Option<String>> {
    match encoded::dict_get(journal, field)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        _ => Err(encoded::install_error(
            "payload transaction journal is invalid",
        )),
    }
}

fn journal_snapshot_sha(journal: &Value) -> errors::Result<Option<String>> {
    journal_optional_text(journal, "snapshot_sha256")
}

fn previous_pair(journal: &Value) -> errors::Result<Option<generation::Selection>> {
    let previous = journal_optional_text(journal, "previous_generation")?;
    let predecessor = journal_optional_text(journal, "previous_predecessor")?;
    Ok(previous.map(|active| generation::Selection {
        active,
        predecessor,
    }))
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

fn remaining_after_purge(value: &Value) -> errors::Result<Vec<String>> {
    let items = match openai_responses_proxy_rust_runtime::json_value::tuple_items(value) {
        Some(items) => items,
        None => return Err(encoded::install_error("payload disposal result is invalid")),
    };
    if let Some(first) = items.first().and_then(Value::as_array) {
        return Ok(first
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect());
    }
    Ok(items
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect())
}

/// Return whether a reverse transition targets the selected predecessor itself.
pub fn reuses_retained_generation(journal: &Value) -> errors::Result<bool> {
    let transaction_id = encoded::dict_get(journal, "transaction_id")?.unwrap_or(Value::Null);
    let predecessor = encoded::dict_get(journal, "previous_predecessor")?.unwrap_or(Value::Null);
    Ok(encoded::value_eq(&transaction_id, &predecessor))
}

fn require_real_directory(root: &Path) -> errors::Result<()> {
    if is_symlink(root) || !is_dir(root) {
        return Err(encoded::install_error(
            "payload transaction root is not a real directory",
        ));
    }
    Ok(())
}

fn remove_transaction_root(
    ctx: &InstallationContext,
    snapshot_sha256: Option<&str>,
) -> errors::Result<()> {
    let root = records::transaction_root(ctx);
    if !exists_or_symlink(&root) {
        return Ok(());
    }
    require_real_directory(&root)?;
    let relative = format!("rollback/{}", command::SNAPSHOT_FILENAME);
    let installed_relative = format!("rollback/{}", inventory::INSTALLED_RELEASE_STATE_FILENAME);
    let mut files = Map::new();
    if let Some(snapshot) = snapshot_sha256 {
        files.insert(relative.clone(), Value::String(snapshot.to_string()));
    }
    let installed_backup = root.join(&installed_relative);
    if exists_or_symlink(&installed_backup) {
        let file = owned_files::regular_file(&root, &installed_relative, "installed state backup")?;
        files.insert(
            installed_relative.clone(),
            Value::String(digest::sha256_file(&file)?),
        );
    }
    owned_files::remove_empty_owned_directories(&root, &[relative, installed_relative])?;
    let remaining = projection::purge_owned_files(&root, &Value::Object(files))?;
    let remaining = remaining_after_purge(&remaining)?;
    if !remaining.is_empty() {
        return Err(encoded::install_error(format!(
            "unknown transaction content remains: {}",
            remaining.join(", ")
        )));
    }
    if exists_or_symlink(&root) {
        return Err(encoded::install_error(
            "payload transaction cleanup did not remove the transaction",
        ));
    }
    Ok(())
}

fn remove_stale_root_temporaries(ctx: &InstallationContext) -> errors::Result<()> {
    let install = Path::new(&ctx.install_dir);
    if !exists_or_symlink(install) {
        return Ok(());
    }
    owned_files::remove_stale_temporaries(install, generation::SELECTOR_FILENAME)?;
    let installed = records::installed_path(ctx);
    let name = installed
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    owned_files::remove_stale_temporaries(install, &name)
}

fn retained_predecessor(
    ctx: &InstallationContext,
    previous: &str,
) -> errors::Result<Option<String>> {
    let predecessor = generation::path(ctx, previous)?;
    if !exists_or_symlink(&predecessor) {
        return Ok(None);
    }
    Ok(Some(previous.to_string()))
}

fn select_retention(
    ctx: &InstallationContext,
    journal: &Value,
) -> errors::Result<generation::Selection> {
    let active = journal_text(journal, "transaction_id")?;
    let fresh = encoded::dict_get(journal, "fresh")?.unwrap_or(Value::Bool(false));
    let previous_generation = journal_optional_text(journal, "previous_generation")?;
    let predecessor = if fresh == Value::Bool(true) || previous_generation.is_none() {
        None
    } else {
        retained_predecessor(ctx, previous_generation.as_deref().unwrap_or(""))?
    };
    let selection = generation::Selection {
        active: active.clone(),
        predecessor: predecessor.clone(),
    };
    match generation::select(ctx, &active, predecessor.as_deref()) {
        Ok(()) => Ok(selection),
        Err(error) => {
            let _ = records::write_journal(
                ctx,
                records::JournalWrite {
                    transaction_id: active,
                    version: journal_text(journal, "version")?,
                    receipt_sha256: journal_text(journal, "receipt_sha256")?,
                    state: "recovery_required".to_string(),
                    fresh: fresh == Value::Bool(true),
                    previous_generation,
                    previous_predecessor: journal_optional_text(journal, "previous_predecessor")?,
                    phase: Some("activated".to_string()),
                    reason: Some("finalization failed".to_string()),
                    files: Some(removal_map(journal)?),
                    snapshot_sha256: journal_snapshot_sha(journal)?,
                },
            );
            Err(error)
        }
    }
}

fn removal_map(journal: &Value) -> errors::Result<Map<String, Value>> {
    let files = records::removal_files(journal)?;
    files
        .as_object()
        .cloned()
        .ok_or_else(|| encoded::install_error("payload removal inventory is invalid"))
}

/// Persist terminal effects before deleting any recovery input.
pub fn complete_transaction(
    ctx: &InstallationContext,
    journal: &Value,
    outcome: &str,
) -> errors::Result<Value> {
    let mut terminal = journal.as_object().cloned().unwrap_or_default();
    terminal.remove("phase");
    terminal.remove("reason");
    terminal.insert("state".to_string(), Value::String(outcome.to_string()));
    if outcome != "rolled_back" {
        terminal.remove("files");
    }
    let terminal = Value::Object(terminal);
    records::store_journal(ctx, &terminal)?;
    finish_cleanup(ctx, &terminal)
}

fn remove_candidate_generation(ctx: &InstallationContext, journal: &Value) -> errors::Result<()> {
    if reuses_retained_generation(journal)? {
        return Ok(());
    }
    let candidate = journal_text(journal, "transaction_id")?;
    let prefix = format!("{}/{candidate}/", generation::GENERATIONS_DIRNAME);
    let files = removal_map(journal)?;
    let mut relative = Map::new();
    for (name, expected) in files {
        let stripped = name
            .strip_prefix(&prefix)
            .ok_or_else(|| encoded::install_error("payload transaction disposal is invalid"))?;
        relative.insert(stripped.to_string(), expected);
    }
    generation::remove(ctx, &candidate, &Value::Object(relative))
}

fn installed_backup_path(ctx: &InstallationContext) -> std::path::PathBuf {
    records::transaction_root(ctx)
        .join("rollback")
        .join(inventory::INSTALLED_RELEASE_STATE_FILENAME)
}

/// Preserve the prior installed release record before an activated candidate can write one.
pub fn backup_installed_state(ctx: &InstallationContext) -> errors::Result<()> {
    let installed = records::installed_path(ctx);
    if !exists_or_symlink(&installed) {
        return Ok(());
    }
    let bytes = owned_files::read_bytes(
        &installed,
        Path::new(&ctx.install_dir),
        "installed release state",
    )?;
    owned_files::write_bytes(&installed_backup_path(ctx), &bytes, 0o600, None)
}

/// Restore the installed release record after an activated candidate did not finalize.
pub fn restore_installed_state(ctx: &InstallationContext) -> errors::Result<()> {
    let root = records::transaction_root(ctx);
    let backup = installed_backup_path(ctx);
    let target = records::installed_path(ctx);
    if exists_or_symlink(&backup) {
        let bytes = owned_files::read_bytes(&backup, &root, "installed state backup")?;
        return owned_files::write_bytes(&target, &bytes, 0o600, Some(Path::new(&ctx.install_dir)));
    }
    match std::fs::remove_file(encoded::fs_path(&target)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(encoded::install_error(
            "installed release state rollback failed",
        )),
    }
}

/// Restore the exact prior selector and command before disposal continues.
pub fn restore_prior_projection(
    ctx: &InstallationContext,
    journal: &Value,
    previous: Option<&generation::Selection>,
) -> errors::Result<()> {
    let selection = generation::read(ctx)?;
    let candidate = journal_text(journal, "transaction_id")?;
    let candidate_ctx = generation::context(ctx, &candidate)?;
    let selected_candidate = generation::Selection {
        active: candidate.clone(),
        predecessor: previous.map(|pair| pair.active.clone()),
    };
    let matches_candidate = selection.as_ref() == Some(&selected_candidate);
    let matches_previous = selection.as_ref() == previous;
    if !matches_candidate && !matches_previous {
        return Err(encoded::install_error(
            "payload transaction selection changed",
        ));
    }
    let snapshot = command::read_snapshot(
        &records::transaction_root(ctx).join("rollback"),
        journal_snapshot_sha(journal)?.as_deref(),
    )?;
    let restore_ctx = previous
        .map(|previous| generation::context(ctx, &previous.active))
        .transpose()?;
    if !matches_previous {
        command::require_detachable(
            Path::new(&ctx.command),
            Path::new(&candidate_ctx.executable),
            &snapshot,
        )?;
    } else if previous.is_none() {
        command::require_absent(Path::new(&ctx.command))?;
    } else {
        command::require_restorable(
            Path::new(&ctx.command),
            Path::new(&restore_ctx.as_ref().unwrap().executable),
            &snapshot,
        )?;
    }
    if !matches_previous {
        command::detach(
            Path::new(&ctx.command),
            Path::new(&candidate_ctx.executable),
            &snapshot,
        )?;
        match previous {
            None => generation::clear(ctx)?,
            Some(previous) => {
                generation::select(ctx, &previous.active, previous.predecessor.as_deref())?
            }
        }
    }
    match previous {
        None => command::require_absent(Path::new(&ctx.command)),
        Some(_) => command::restore(
            Path::new(&ctx.command),
            Path::new(&restore_ctx.as_ref().unwrap().executable),
            &snapshot,
        ),
    }
}

/// Resume only disposal; terminal projections and supervision remain unchanged.
pub fn finish_cleanup(ctx: &InstallationContext, journal: &Value) -> errors::Result<Value> {
    remove_stale_root_temporaries(ctx)?;
    let state = journal_state(journal)?;
    let mut working = journal.clone();
    match state.as_str() {
        "purged" => {
            let files = removal_map(&working)?;
            let root = Path::new(&ctx.install_dir);
            let mut files = files;
            if let Some(selector) = files.remove(generation::SELECTOR_FILENAME)
                && exists_or_symlink(&root.join(generation::SELECTOR_FILENAME))
            {
                let mut single = Map::new();
                single.insert(generation::SELECTOR_FILENAME.to_string(), selector);
                projection::purge_owned_files(root, &Value::Object(single))?;
            }
            let remaining = projection::purge_owned_files(root, &Value::Object(files))?;
            let remaining = remaining_after_purge(&remaining)?;
            if !remaining.is_empty() {
                return Err(encoded::install_error(format!(
                    "unknown install content remains: {}",
                    remaining.join(", ")
                )));
            }
            if is_dir(root) {
                let empty = std::fs::read_dir(encoded::fs_path(root))
                    .map(|mut entries| entries.next().is_none())
                    .unwrap_or(false);
                if empty {
                    let _ = std::fs::remove_dir(encoded::fs_path(root));
                }
            }
        }
        "finalized" => {
            let selection = generation::read(ctx)?
                .ok_or_else(|| encoded::install_error("finalized transaction selection changed"))?;
            if selection.active != journal_text(&working, "transaction_id")? {
                return Err(encoded::install_error(
                    "finalized transaction selection changed",
                ));
            }
            if working.get("files").is_none() {
                let files = generation::disposal_files(ctx, &selection)?;
                if let Some(map) = working.as_object_mut() {
                    map.insert("files".to_string(), files);
                }
                records::store_journal(ctx, &working)?;
            }
            let files = records::removal_files(&working)?;
            generation::prune(ctx, &selection, &files)?;
        }
        "rolled_back" => {
            remove_candidate_generation(ctx, &working)?;
            let fresh = encoded::dict_get(&working, "fresh")?.unwrap_or(Value::Bool(false));
            let install = Path::new(&ctx.install_dir);
            if fresh == Value::Bool(true) && is_dir(install) {
                let empty = std::fs::read_dir(encoded::fs_path(install))
                    .map(|mut entries| entries.next().is_none())
                    .unwrap_or(false);
                if empty {
                    let _ = std::fs::remove_dir(encoded::fs_path(install));
                }
            }
        }
        "closed" => {}
        _ => {
            return Err(encoded::install_error(
                "payload transaction is not terminal",
            ));
        }
    }
    remove_transaction_root(ctx, journal_snapshot_sha(&working)?.as_deref())?;
    match std::fs::remove_file(encoded::fs_path(&records::journal_path(ctx))) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(encoded::install_error("payload transaction cleanup failed")),
    }
    Ok(json!({
        "transaction_id": journal_text(&working, "transaction_id")?,
        "version": journal_text(&working, "version")?,
        "state": state,
    }))
}

/// Record one serving installation and close its retained transaction.
pub fn close_finalized(ctx: &InstallationContext, journal: &Value) -> errors::Result<Value> {
    select_retention(ctx, journal)?;
    complete_transaction(ctx, journal, "finalized")
}

/// Recover an unfinished transaction from its journal, rolling back or finalizing as its state requires.
pub fn recover(ctx: &InstallationContext) -> errors::Result<Value> {
    let journal = records::read_journal(ctx)?;
    let state = journal_state(&journal)?;
    match state.as_str() {
        "prepared" | "materialized" | "activated" | "recovery_required" => {
            let previous = previous_pair(&journal)?;
            let rollback = records::transaction_root(ctx).join("rollback");
            if journal_snapshot_sha(&journal)?.is_some() && exists_or_symlink(&rollback) {
                restore_prior_projection(ctx, &journal, previous.as_ref())?;
            }
            if state == "activated"
                || (state == "recovery_required"
                    && journal_optional_text(&journal, "phase")?.as_deref() == Some("activated"))
            {
                restore_installed_state(ctx)?;
            }
            complete_transaction(ctx, &journal, "rolled_back")
        }
        "finalized" => close_finalized(ctx, &journal),
        "closed" | "rolled_back" | "purged" => finish_cleanup(ctx, &journal),
        _ => Err(encoded::install_error(
            "payload transaction is not recoverable",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_generation_is_recognized_by_its_own_transaction_id() {
        assert!(
            reuses_retained_generation(&json!({
                "transaction_id": "a".repeat(32),
                "previous_predecessor": "a".repeat(32),
            }))
            .unwrap()
        );
        assert!(
            !reuses_retained_generation(&json!({
                "transaction_id": "a".repeat(32),
                "previous_predecessor": "b".repeat(32),
            }))
            .unwrap()
        );
    }

    #[test]
    fn purge_result_reads_either_tuple_shape() {
        assert_eq!(
            remaining_after_purge(&json!({"$tuple": [["a"]]})).unwrap(),
            vec!["a".to_string()]
        );
        assert_eq!(
            remaining_after_purge(&json!({"$tuple": ["a", "b"]})).unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
    }
}
