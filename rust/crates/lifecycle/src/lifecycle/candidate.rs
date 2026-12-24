//! Validation and materialization of one admitted native payload candidate.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use serde_json::{Map, Value};

use openai_responses_proxy_rust_runtime::identity;
use openai_responses_proxy_rust_serving::serving::{digest, inventory};

use super::artifact::{AdmittedArtifact, ArtifactFile};
use super::context::RuntimeContext;
use super::owned_files;
use super::projection;
use super::records;
use super::system_tools;

fn invalid(message: &str) -> String {
    message.to_string()
}

fn is_runtime_state(name: &str) -> bool {
    let product = format!("{}_", identity::ENVIRONMENT_PREFIX);
    name.starts_with(&product)
        || name.starts_with("PYTHON")
        || name.starts_with("PYINSTALLER_")
        || name.starts_with("_PYI_")
}

/// Build the secret-free environment for a native child of one installed generation.
pub fn native_environment(install_root: &Path, state_root: &Path) -> Vec<(String, String)> {
    let absolute = |path: &Path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    };
    let mut environment: Vec<(String, String)> = std::env::vars()
        .filter(|(name, _)| name != "PATH" && !is_runtime_state(name))
        .collect();
    environment.push((
        format!("{}_HOME", identity::ENVIRONMENT_PREFIX),
        absolute(install_root).to_string_lossy().into_owned(),
    ));
    environment.push((
        format!("{}_STATE_HOME", identity::ENVIRONMENT_PREFIX),
        absolute(state_root).to_string_lossy().into_owned(),
    ));
    environment.push((
        "PATH".to_string(),
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string()),
    ));
    environment
}

fn digests(artifact: &AdmittedArtifact) -> Map<String, Value> {
    let mut digests = Map::new();
    for ArtifactFile { path, sha256, .. } in &artifact.files {
        digests.insert(path.clone(), Value::String(sha256.clone()));
    }
    digests
}

/// Build the installed manifest for one validated candidate.
pub fn manifest_for(artifact: &AdmittedArtifact) -> Result<Value, String> {
    projection::manifest_for_digests(
        &artifact.version,
        &Value::Object(digests(artifact)),
        &artifact.receipt_sha256,
    )
}

/// Reject an admitted candidate whose payload contract is inconsistent.
pub fn validate(artifact: &AdmittedArtifact) -> Result<(), String> {
    if !records::is_version_text(&artifact.version) {
        return Err(invalid("released payload version is invalid"));
    }
    if !digest::is_sha256_text(&artifact.receipt_sha256) {
        return Err(invalid("released payload receipt digest is invalid"));
    }
    if artifact.receipt.get("version").and_then(Value::as_str) != Some(&artifact.version) {
        return Err(invalid("released payload receipt version mismatch"));
    }
    let paths: Vec<&str> = artifact
        .files
        .iter()
        .map(|blob| blob.path.as_str())
        .collect();
    let unique: BTreeSet<&str> = paths.iter().copied().collect();
    let required = inventory::executable();
    if unique.len() != paths.len()
        || !paths.iter().any(|path| *path == required)
        || paths.iter().any(|path| !inventory::is_runtime_file(path))
    {
        return Err(invalid("released payload file set mismatch"));
    }
    for blob in &artifact.files {
        if blob.mode != "100644" && blob.mode != "100755" {
            return Err(invalid(&format!(
                "released payload mode is invalid: {}",
                blob.path
            )));
        }
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&blob.content);
        let observed = format!("{:x}", hasher.finalize());
        if observed != blob.sha256 {
            return Err(invalid(&format!(
                "released payload digest mismatch: {}",
                blob.path
            )));
        }
    }
    let manifest = manifest_for(artifact)?;
    let serving = artifact
        .receipt
        .get("serving_files")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("released payload serving file set mismatch"))?;
    let serving_paths: Vec<&str> = serving.iter().filter_map(Value::as_str).collect();
    if serving_paths != paths {
        return Err(invalid("released payload serving file set mismatch"));
    }
    if artifact
        .receipt
        .get("serving_payload_sha256")
        .and_then(Value::as_str)
        != manifest
            .get("serving_payload_sha256")
            .and_then(Value::as_str)
    {
        return Err(invalid("released payload serving identity mismatch"));
    }
    Ok(())
}

/// Refuse to overwrite a candidate path that is not owned by the prior projection.
pub fn reject_unowned_collisions(
    ctx: &RuntimeContext,
    previous_owned: &BTreeSet<String>,
    candidate_paths: &[String],
) -> Result<(), String> {
    let payload_dir = ctx.payload_dir();
    let install = Path::new(&payload_dir);
    let mut paths: Vec<&str> = candidate_paths.iter().map(String::as_str).collect();
    paths.extend(owned_files::OWNED_PAYLOAD_METADATA.iter().copied());
    for relative in paths {
        if previous_owned.contains(relative) {
            continue;
        }
        let path = owned_files::path(install, relative);
        if std::fs::symlink_metadata(super::encoded::fs_path(&path)).is_ok() {
            return Err(invalid(&format!("candidate unowned collision: {relative}")));
        }
    }
    Ok(())
}

/// Write candidate bytes, manifest, receipt and runtime configuration into one generation.
pub fn write_projection(ctx: &RuntimeContext, artifact: &AdmittedArtifact) -> Result<(), String> {
    let payload_dir = ctx.payload_dir();
    let install = Path::new(&payload_dir);
    for blob in &artifact.files {
        let target = owned_files::path(install, &blob.path);
        let mode = if blob.mode == "100755" { 0o755 } else { 0o644 };
        owned_files::write_bytes(&target, &blob.content, mode, Some(install))?;
        let observed = digest::sha256_file(&target)?;
        if observed != blob.sha256 {
            return Err(invalid(&format!(
                "installed payload digest mismatch: {}",
                blob.path
            )));
        }
    }
    owned_files::write_bytes(
        &install.join(inventory::MANIFEST_FILENAME),
        &projection::manifest_bytes(&manifest_for(artifact)?)?,
        0o600,
        Some(install),
    )?;
    owned_files::write_bytes(
        &install.join(inventory::RELEASE_RECEIPT_FILENAME),
        &digest::canonical_json(artifact.receipt.clone())?,
        0o600,
        Some(install),
    )?;
    Ok(())
}

/// Start the exact installed native executable before supervision begins.
pub fn prewarm(ctx: &RuntimeContext) -> Result<(), String> {
    let payload_dir = ctx.payload_dir();
    let environment = native_environment(Path::new(&payload_dir), Path::new(&ctx.log_dir));
    let output = system_tools::run_bounded_with_env(
        Path::new(&ctx.executable),
        &[openai_responses_proxy_rust_serving::serving::roles::PREWARM_MODE],
        None,
        &environment,
        Duration::from_secs(120),
        "native bundle prewarm",
    )?;
    if output.code != 0 {
        return Err(invalid(&format!(
            "native bundle prewarm failed (exit {})",
            output.code
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_environment_replaces_product_state_without_leaking_foreign_values() {
        let environment = native_environment(Path::new("/opt/install"), Path::new("/var/log"));
        let home = format!("{}_HOME", identity::ENVIRONMENT_PREFIX);
        let state = format!("{}_STATE_HOME", identity::ENVIRONMENT_PREFIX);
        assert_eq!(
            environment
                .iter()
                .filter(|(name, _)| name == &home)
                .map(|(_, value)| value.as_str())
                .collect::<Vec<&str>>(),
            vec!["/opt/install"]
        );
        assert_eq!(
            environment
                .iter()
                .filter(|(name, _)| name == &state)
                .map(|(_, value)| value.as_str())
                .collect::<Vec<&str>>(),
            vec!["/var/log"]
        );
    }
}
