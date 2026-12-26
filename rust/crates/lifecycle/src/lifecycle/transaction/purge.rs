//! Exact disposal authority for a full uninstall.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::digest;

use super::super::{
    context::InstallationContext, encoded, generation, owned_files, projection, records,
};
use super::completion::finish_cleanup;
use super::support::exists_or_symlink;

fn purged_release(ctx: &InstallationContext) -> errors::Result<(String, String)> {
    if let Some(installed) = records::read_installed(ctx)? {
        let version = records::require_version(&installed)?;
        let receipt = encoded::dict_get(&installed, "receipt_sha256")?.unwrap_or(Value::Null);
        let Value::String(receipt) = receipt else {
            return Err(encoded::install_error("installed release state is invalid"));
        };
        return Ok((version, receipt));
    }
    let selection = generation::read(ctx)?
        .ok_or_else(|| {
            encoded::install_error(
                "payload generations have neither a selector nor an installed record; their content is preserved",
            )
        })?;
    let manifest = owned_files::read_json_object(
        &projection::payload_manifest_path(&generation::context(ctx, &selection.active)?),
        "installed payload manifest",
    )?;
    let release = manifest.get("release").cloned().unwrap_or(Value::Null);
    let receipt = manifest
        .get("release_receipt_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    if !records::is_version(&release)?.as_bool().unwrap_or(false) || !digest::is_sha256(&receipt) {
        return Err(encoded::install_error(
            "installed payload manifest is invalid",
        ));
    }
    Ok((
        release.as_str().unwrap_or("").to_string(),
        receipt.as_str().unwrap_or("").to_string(),
    ))
}

/// Record exact disposal authority after supervision and processes have exited.
pub fn purge(ctx: &InstallationContext) -> errors::Result<Value> {
    if records::status(ctx)?.is_some() {
        return Err(encoded::install_error(
            "complete payload recovery before uninstalling",
        ));
    }
    let root = Path::new(&ctx.install_dir);
    let owned = generation::owned_contexts(ctx)?;
    if owned.is_empty() {
        return Err(encoded::install_error(
            "the install directory holds no payload generation that this product owns; its content is preserved",
        ));
    }
    let (version, receipt_sha256) = purged_release(ctx)?;
    let mut files = Map::new();
    for selected in &owned {
        let payload_dir = selected.payload_dir();
        let payload_root = Path::new(&payload_dir);
        let generation_name = payload_root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let owned_files_map = projection::owned_payload_files(selected)?;
        let Some(entries) = encoded::dict_view(&owned_files_map) else {
            return Err(encoded::install_error(
                "installed payload purge inventory is invalid",
            ));
        };
        for (relative, expected) in entries {
            let path = format!(
                "{}/{generation_name}/{relative}",
                generation::GENERATIONS_DIRNAME
            );
            if !root.join(&path).starts_with(root) {
                return Err(encoded::install_error("payload removal path is invalid"));
            }
            files.insert(path, expected.clone());
        }
    }
    for target in [generation::selector_path(ctx), records::installed_path(ctx)] {
        if exists_or_symlink(&target) {
            let relative = target
                .strip_prefix(root)
                .map_err(|_| encoded::install_error("payload removal path is invalid"))?
                .to_string_lossy()
                .into_owned();
            let file = owned_files::regular_file(root, &relative, "payload removal")?;
            files.insert(relative, Value::String(digest::sha256_file(&file)?));
        }
    }
    let journal = json!({
        "schema_version": records::TRANSACTION_JOURNAL_SCHEMA,
        "transaction_id": encoded::uuid_hex32(),
        "version": version,
        "receipt_sha256": receipt_sha256,
        "fresh": false,
        "state": "purged",
        "files": files,
    });
    records::removal_files(&journal)?;
    records::store_journal(ctx, &journal)?;
    finish_cleanup(ctx, &journal)
}
