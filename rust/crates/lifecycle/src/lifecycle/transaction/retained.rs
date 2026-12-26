//! Reverse transition from a verified retained predecessor.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::Map;

use openai_responses_proxy_rust_serving::serving::identity as payload_identity;

use super::super::{context::InstallationContext, generation, records};
use super::execution::{PayloadTransaction, Source};
use super::support::{install_error, require_no_transaction};

/// Begin one reverse transition from a verified retained predecessor generation.
pub fn begin_retained(
    ctx: &InstallationContext,
    predecessor_generation: &str,
) -> errors::Result<PayloadTransaction> {
    let installed = records::read_installed(ctx)?
        .ok_or_else(|| install_error("retained rollback requires an installed release"))?;
    let installed_version = records::require_version(&installed)?;
    let selection = generation::read(ctx)?
        .ok_or_else(|| install_error("retained rollback selection changed before transition"))?;
    if selection.predecessor.as_deref() != Some(predecessor_generation) {
        return Err(install_error(
            "retained rollback selection changed before transition",
        ));
    }
    let predecessor_ctx = generation::context(ctx, predecessor_generation)?;
    let predecessor =
        payload_identity::committed_payload(Path::new(&predecessor_ctx.executable))
            .ok_or_else(|| install_error("retained rollback predecessor identity is invalid"))?;
    if predecessor.release == installed_version {
        return Err(install_error(
            "retained rollback predecessor equals the installed release",
        ));
    }
    require_no_transaction(ctx)?;
    records::write_journal(
        ctx,
        records::JournalWrite {
            transaction_id: predecessor_generation.to_string(),
            version: predecessor.release.clone(),
            receipt_sha256: predecessor.release_receipt_sha256.clone(),
            state: "prepared".to_string(),
            fresh: false,
            previous_generation: Some(selection.active.clone()),
            previous_predecessor: Some(predecessor_generation.to_string()),
            phase: None,
            reason: None,
            files: Some(Map::new()),
            snapshot_sha256: None,
        },
    )?;
    Ok(PayloadTransaction {
        ctx: ctx.clone(),
        source: Source::Retained {
            identity: predecessor.clone(),
        },
        transaction_id: predecessor_generation.to_string(),
        version: predecessor.release,
        receipt_sha256: predecessor.release_receipt_sha256,
        fresh: false,
        previous_selection: Some(selection.clone()),
        previous_generation: Some(selection.active),
        previous_predecessor: selection.predecessor,
        state: "prepared".to_string(),
    })
}
