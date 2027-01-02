//! Forward and reverse payload transitions.

use openai_responses_proxy_rust_runtime::errors;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_serving::serving::{identity as payload_identity, inventory};

use super::super::{
    artifact::AdmittedArtifact, candidate, command, context::InstallationContext,
    context::RuntimeContext, encoded, generation, owned_files, projection, records, runtime_spec,
};
use super::completion;
use super::support::{
    empty_or_absent_control_root, exists_or_symlink, install_error, require_no_transaction,
};

fn sha256_bytes(content: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content);
    format!("{:x}", hasher.finalize())
}

#[derive(Clone, Debug)]
pub(super) enum Source {
    New(AdmittedArtifact),
    Retained {
        identity: payload_identity::LoadedPayloadIdentity,
    },
}

/// Single-use owner of one payload, journal and rollback projection.
#[derive(Clone, Debug)]
pub struct PayloadTransaction {
    pub(super) ctx: InstallationContext,
    pub(super) source: Source,
    pub(super) transaction_id: String,
    pub(super) version: String,
    pub(super) receipt_sha256: String,
    pub(super) fresh: bool,
    pub(super) previous_selection: Option<generation::Selection>,
    pub(super) previous_generation: Option<String>,
    pub(super) previous_predecessor: Option<String>,
    pub(super) state: String,
}

impl PayloadTransaction {
    /// The transaction identifier.
    #[must_use]
    pub fn transaction_id(&self) -> &str {
        &self.transaction_id
    }

    /// The target release version.
    #[must_use]
    pub fn release(&self) -> &str {
        &self.version
    }

    /// Digest of the release asset receipt.
    #[must_use]
    pub fn receipt_sha256(&self) -> &str {
        &self.receipt_sha256
    }

    /// Whether this is a fresh install.
    #[must_use]
    pub fn fresh(&self) -> bool {
        self.fresh
    }

    /// The runtime context for this transaction's candidate generation.
    pub fn context(&self) -> errors::Result<RuntimeContext> {
        generation::context(&self.ctx, &self.transaction_id)
    }

    /// Return the source-side successor identity used for health proof.
    pub fn expected(&self) -> errors::Result<Value> {
        match &self.source {
            Source::Retained { identity } => {
                let mut value = Value::Object(identity.identity_fields());
                if let Some(map) = value.as_object_mut() {
                    map.insert(
                        "transaction_id".to_string(),
                        Value::String(self.transaction_id.clone()),
                    );
                    map.insert(
                        "release".to_string(),
                        Value::String(identity.release.clone()),
                    );
                }
                Ok(value)
            }
            Source::New(artifact) => {
                let manifest = candidate::manifest_for(artifact)?;
                let manifest_sha256 = sha256_bytes(&projection::manifest_bytes(&manifest)?);
                Ok(json!({
                    "transaction_id": self.transaction_id,
                    "release": self.version,
                    "manifest_sha256": manifest_sha256,
                    "serving_payload_sha256": manifest
                        .get("serving_payload_sha256")
                        .cloned()
                        .unwrap_or(Value::Null),
                    "release_receipt_sha256": self.receipt_sha256,
                }))
            }
        }
    }

    fn owned_journal(&self, for_rollback: bool) -> errors::Result<Value> {
        let journal = records::read_journal(&self.ctx)?;
        let transaction_id = journal
            .get("transaction_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if transaction_id != self.transaction_id {
            return Err(install_error(
                "payload transaction no longer owns the current journal",
            ));
        }
        let state = journal.get("state").and_then(Value::as_str).unwrap_or("");
        if records::TERMINAL_STATES.contains(&state)
            && !(for_rollback && matches!(state, "closed" | "rolled_back"))
        {
            return Err(install_error(
                "payload transaction is terminal; complete recovery",
            ));
        }
        Ok(journal)
    }

    fn write_journal(&self) -> errors::Result<()> {
        let journal = self.owned_journal(false)?;
        let files = records::removal_files(&journal)?
            .as_object()
            .cloned()
            .unwrap_or_default();
        records::write_journal(
            &self.ctx,
            records::JournalWrite {
                transaction_id: self.transaction_id.clone(),
                version: self.version.clone(),
                receipt_sha256: self.receipt_sha256.clone(),
                state: self.state.clone(),
                fresh: self.fresh,
                previous_generation: self.previous_generation.clone(),
                previous_predecessor: self.previous_predecessor.clone(),
                phase: None,
                reason: None,
                files: Some(files),
                snapshot_sha256: journal
                    .get("snapshot_sha256")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            },
        )
    }

    fn require_committed_payload_integrity(&self) -> errors::Result<()> {
        let verified = projection::verify_payload_manifest(&self.context()?)?;
        let parts = openai_responses_proxy_rust_runtime::json_value::tuple_items(&verified);
        let ok = parts
            .and_then(|items| items.first())
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if ok {
            return Ok(());
        }
        let detail = parts
            .and_then(|items| items.get(1))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        Err(install_error(format!(
            "committed payload integrity check failed: {detail}"
        )))
    }

    /// Materialize one immutable candidate without changing the active generation.
    pub fn commit_projection(&mut self) -> errors::Result<()> {
        if self.state != "prepared" {
            return Err(install_error("payload transaction is not prepared"));
        }
        let journal = self.owned_journal(false)?;
        let root = records::transaction_root(&self.ctx);
        std::fs::create_dir(encoded::fs_path(&root))
            .map_err(|_| install_error("payload transaction root is unavailable"))?;
        let _ = std::fs::set_permissions(
            encoded::fs_path(&root),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        );
        let rollback = root.join("rollback");
        std::fs::create_dir(encoded::fs_path(&rollback))
            .map_err(|_| install_error("payload transaction rollback store is unavailable"))?;
        let _ = std::fs::set_permissions(
            encoded::fs_path(&rollback),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        );
        let mut mutated = false;
        let result = (|| -> errors::Result<()> {
            if let Source::Retained { identity } = &self.source {
                let candidate = self.context()?;
                let observed =
                    payload_identity::committed_payload(Path::new(&candidate.executable));
                if observed.as_ref() != Some(identity) {
                    return Err(install_error(
                        "retained rollback predecessor changed before materialization",
                    ));
                }
            }
            let candidate_ctx = self.context()?;
            let owner = generation::selected_context(&self.ctx)?.unwrap_or(candidate_ctx.clone());
            let snapshot =
                command::snapshot(Path::new(&self.ctx.command), Path::new(&owner.executable))?;
            let snapshot_sha256 = sha256_bytes(&command::snapshot_bytes(&snapshot)?);
            let mut journal_map = journal.as_object().cloned().unwrap_or_default();
            journal_map.insert(
                "snapshot_sha256".to_string(),
                Value::String(snapshot_sha256),
            );
            records::store_journal(&self.ctx, &Value::Object(journal_map))?;
            command::write_snapshot(&rollback, &snapshot)?;
            completion::backup_installed_state(&self.ctx)?;
            match &self.source {
                Source::Retained { .. } => {
                    candidate::prewarm(&candidate_ctx)?;
                }
                Source::New(artifact) => {
                    let paths: Vec<String> = artifact
                        .files
                        .iter()
                        .map(|blob| blob.path.clone())
                        .collect();
                    candidate::reject_unowned_collisions(&candidate_ctx, &BTreeSet::new(), &paths)?;
                    mutated = true;
                    candidate::write_projection(&candidate_ctx, artifact)?;
                    runtime_spec::write(&candidate_ctx)?;
                    self.require_committed_payload_integrity()?;
                    candidate::prewarm(&candidate_ctx)?;
                }
            }
            self.state = "materialized".to_string();
            self.write_journal()
        })();
        if let Err(error) = result {
            if !mutated {
                let _ = completion::complete_transaction(
                    &self.ctx,
                    &self.owned_journal(false)?,
                    "closed",
                );
                self.state = "rolled_back".to_string();
            } else if let Err(rollback_error) = self.rollback() {
                return Err(install_error(format!(
                    "payload commit failed: {error}; rollback failed: {rollback_error}"
                )));
            }
            return Err(error);
        }
        Ok(())
    }

    /// Atomically select and project the already materialized candidate.
    pub fn activate(&mut self) -> errors::Result<()> {
        if self.state != "materialized" {
            return Err(install_error("payload transaction is not materialized"));
        }
        let journal = self.owned_journal(false)?;
        let rollback = records::transaction_root(&self.ctx).join("rollback");
        let snapshot = command::read_snapshot(
            &rollback,
            journal.get("snapshot_sha256").and_then(Value::as_str),
        )?;
        let predecessor = self
            .previous_selection
            .as_ref()
            .map(|selection| selection.active.clone());
        generation::select(&self.ctx, &self.transaction_id, predecessor.as_deref())?;
        let control = generation::require_selected_context(&self.ctx)?;
        command::project(
            Path::new(&self.ctx.command),
            Path::new(&control.executable),
            Some(&snapshot),
        )?;
        self.state = "activated".to_string();
        self.write_journal()
    }

    /// Record installation success only after deployment proves SERVING.
    pub fn finalize(&mut self, runtime: &Value) -> errors::Result<()> {
        if self.state != "activated" {
            return Err(install_error("payload transaction is not activated"));
        }
        let journal = self.owned_journal(false)?;
        let installed = json!({
            "schema_version": records::INSTALLED_RELEASE_STATE_SCHEMA,
            "version": self.version,
            "receipt_sha256": self.receipt_sha256,
            "transaction_id": self.transaction_id,
            "command": self.ctx.command,
            "runtime": runtime,
        });
        let encoded =
            openai_responses_proxy_rust_serving::serving::digest::canonical_json(installed)?;
        owned_files::write_bytes(&records::installed_path(&self.ctx), &encoded, 0o600, None)?;
        match completion::close_finalized(&self.ctx, &journal) {
            Ok(_) => {
                self.state = "finalized".to_string();
                Ok(())
            }
            Err(error) => {
                self.state = "recovery_required".to_string();
                Err(error)
            }
        }
    }

    /// Restore the exact prior payload, receipt and command, or their absence.
    pub fn rollback(&mut self) -> errors::Result<()> {
        if self.state == "rolled_back" {
            return Ok(());
        }
        if !matches!(
            self.state.as_str(),
            "prepared" | "materialized" | "activated" | "recovery_required"
        ) {
            return Err(install_error(format!(
                "payload transaction in {} state cannot be rolled back",
                self.state
            )));
        }
        let journal = self.owned_journal(true)?;
        let state = journal.get("state").and_then(Value::as_str).unwrap_or("");
        if matches!(state, "closed" | "rolled_back") {
            completion::finish_cleanup(&self.ctx, &journal)?;
            self.state = "rolled_back".to_string();
            return Ok(());
        }
        if exists_or_symlink(&records::transaction_root(&self.ctx).join("rollback")) {
            completion::restore_prior_projection(
                &self.ctx,
                &journal,
                self.previous_selection.as_ref(),
            )?;
        }
        let phase = journal.get("phase").and_then(Value::as_str);
        if matches!(state, "activated")
            || (state == "recovery_required" && phase == Some("activated"))
        {
            completion::restore_installed_state(&self.ctx)?;
        }
        completion::complete_transaction(&self.ctx, &journal, "rolled_back")?;
        self.state = "rolled_back".to_string();
        Ok(())
    }

    /// Keep committed bytes and rollback while marking an unknown outcome.
    pub fn preserve_for_recovery(&mut self, reason: &str) -> errors::Result<()> {
        if !matches!(self.state.as_str(), "materialized" | "activated") {
            return Err(install_error(
                "only a materialized transaction can require recovery",
            ));
        }
        let journal = self.owned_journal(false)?;
        let phase = self.state.clone();
        self.state = "recovery_required".to_string();
        records::write_journal(
            &self.ctx,
            records::JournalWrite {
                transaction_id: self.transaction_id.clone(),
                version: self.version.clone(),
                receipt_sha256: self.receipt_sha256.clone(),
                state: self.state.clone(),
                fresh: self.fresh,
                previous_generation: self.previous_generation.clone(),
                previous_predecessor: self.previous_predecessor.clone(),
                phase: Some(phase),
                reason: Some(reason.to_string()),
                files: records::removal_files(&journal)?.as_object().cloned(),
                snapshot_sha256: journal
                    .get("snapshot_sha256")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            },
        )
    }
}

/// Claim one admitted release and create its private transaction journal.
pub fn begin(
    ctx: &InstallationContext,
    artifact: AdmittedArtifact,
) -> errors::Result<PayloadTransaction> {
    candidate::validate(&artifact)?;
    let previous = records::read_installed(ctx)?;
    let current_selection = generation::read(ctx)?;
    if previous.is_some() && current_selection.is_none() {
        return Err(install_error(
            "upgrade requires a selected payload generation; uninstall the existing payload explicitly before reinstalling",
        ));
    }
    if previous.is_some() || current_selection.is_some() {
        let control = generation::require_selected_context(ctx)?;
        let control_identity = payload_identity::committed_payload(Path::new(&control.executable))
            .ok_or_else(|| install_error("installed control-plane identity is invalid"))?;
        let comparison = records::compare_versions(&artifact.version, &control_identity.release)?;
        if comparison < 0 {
            return Err(install_error("released payload downgrade is refused"));
        }
        if comparison == 0 {
            return Err(install_error("released payload replay is refused"));
        }
    }
    let install_root = Path::new(&ctx.install_dir);
    let fresh = previous.is_none()
        && current_selection.is_none()
        && empty_or_absent_control_root(install_root)?;
    if previous.is_none() && current_selection.is_none() && !fresh {
        return Err(install_error(
            "installed payload root contains unverified content; remove it explicitly before installing",
        ));
    }
    let previous_generation = current_selection
        .as_ref()
        .map(|selection| selection.active.clone());
    let previous_predecessor = current_selection
        .as_ref()
        .and_then(|selection| selection.predecessor.clone());
    let transaction_id = encoded::uuid_hex32();
    let candidate_ctx = generation::context(ctx, &transaction_id)?;
    let manifest = candidate::manifest_for(&artifact)?;
    let mut candidate_files: HashMap<String, String> = artifact
        .files
        .iter()
        .map(|blob| (blob.path.clone(), blob.sha256.clone()))
        .collect();
    candidate_files.insert(
        inventory::MANIFEST_FILENAME.to_string(),
        sha256_bytes(&projection::manifest_bytes(&manifest)?),
    );
    candidate_files.insert(
        inventory::RELEASE_RECEIPT_FILENAME.to_string(),
        artifact.receipt_sha256.clone(),
    );
    candidate_files.insert(
        runtime_spec::FILENAME.to_string(),
        sha256_bytes(&runtime_spec::content(&candidate_ctx)?),
    );
    require_no_transaction(ctx)?;
    let files: Map<String, Value> = candidate_files
        .into_iter()
        .map(|(relative, digest)| {
            (
                format!(
                    "{}/{transaction_id}/{relative}",
                    generation::GENERATIONS_DIRNAME
                ),
                Value::String(digest),
            )
        })
        .collect();
    records::write_journal(
        ctx,
        records::JournalWrite {
            transaction_id: transaction_id.clone(),
            version: artifact.version.clone(),
            receipt_sha256: artifact.receipt_sha256.clone(),
            state: "prepared".to_string(),
            fresh,
            previous_generation: previous_generation.clone(),
            previous_predecessor: previous_predecessor.clone(),
            phase: None,
            reason: None,
            files: Some(files),
            snapshot_sha256: None,
        },
    )?;
    Ok(PayloadTransaction {
        ctx: ctx.clone(),
        version: artifact.version.clone(),
        receipt_sha256: artifact.receipt_sha256.clone(),
        source: Source::New(artifact),
        transaction_id,
        fresh,
        previous_selection: current_selection,
        previous_generation,
        previous_predecessor,
        state: "prepared".to_string(),
    })
}

#[cfg(test)]
mod tests;
