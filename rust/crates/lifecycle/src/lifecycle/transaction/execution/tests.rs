//! Transaction lifecycle tests.

use super::*;
use crate::lifecycle::artifact::ArtifactFile;
use openai_responses_proxy_rust_serving::serving::digest as serving_digest;

#[test]
fn sha256_bytes_is_lowercase_hex() {
    assert_eq!(
        sha256_bytes(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

fn temp_context() -> InstallationContext {
    let root = std::env::temp_dir().join(format!("orpr-tx-{}", encoded::uuid_hex32()));
    InstallationContext {
        install_dir: root.join("install").to_string_lossy().into_owned(),
        command: root
            .join("home/.local/bin/openai-responses-proxy-rust")
            .to_string_lossy()
            .into_owned(),
        log_dir: root.join("logs").to_string_lossy().into_owned(),
        user_home: root.join("home").to_string_lossy().into_owned(),
        port: 18792,
        proxy_log_max_bytes: 4194304,
        proxy_log_backup_count: 3,
        watchdog_log_max_bytes: 524288,
        watchdog_log_backup_count: 2,
        upstream_timeout: 900.0,
        upstream_read_timeout: 240.0,
        request_body_max_bytes: 67108864,
        request_body_timeout: 30.0,
        sse_buffer_max_bytes: 67108864,
        catalog_timeout: 30.0,
        catalog_max_bytes: 8388608,
        watchdog_interval: 15.0,
        watchdog_max_backoff: 120.0,
        response_failed_compaction_budget: 524288,
        response_failed_max_stages: 3,
    }
}

fn artifact(version: &str) -> AdmittedArtifact {
    let content = b"#!/bin/sh\nexit 0\n".to_vec();
    let path = inventory::executable();
    let sha = sha256_bytes(&content);
    let aggregate =
        inventory::validated_serving_payload_sha256(json!({ path.clone(): sha.clone() })).unwrap();
    let receipt = json!({
        "schema_version": 1,
        "verification_scope": "signed-native-release-asset",
        "version": version,
        "platform": "macos-arm64",
        "archive": format!("openai-responses-proxy-rust-{version}-macos-arm64.tar.gz"),
        "archive_sha256": "0".repeat(64),
        "checksum_manifest_sha256": "1".repeat(64),
        "trust_anchor_sha256": "2".repeat(64),
        "serving_files": [path.clone()],
        "serving_payload_sha256": aggregate,
        "payload": [{
            "path": path.clone(),
            "mode": "100755",
            "blob_oid": sha,
            "sha256": sha,
        }],
    });
    let receipt_sha256 = sha256_bytes(&serving_digest::canonical_json(receipt.clone()).unwrap());
    AdmittedArtifact {
        version: version.to_string(),
        platform: "macos-arm64".to_string(),
        archive: format!("openai-responses-proxy-rust-{version}-macos-arm64.tar.gz"),
        archive_sha256: "0".repeat(64),
        checksum_manifest_sha256: "1".repeat(64),
        trust_anchor_sha256: "2".repeat(64),
        serving_files: vec![path.clone()],
        serving_payload_sha256: receipt["serving_payload_sha256"]
            .as_str()
            .unwrap()
            .to_string(),
        files: vec![ArtifactFile {
            path,
            mode: "100755".to_string(),
            sha256: sha.clone(),
            content,
        }],
        receipt,
        receipt_sha256,
    }
}

#[test]
fn fresh_transaction_finalizes_and_rollback_restores_absence() {
    let ctx = temp_context();
    let mut tx = begin(&ctx, artifact("0.1.0")).unwrap();
    let transaction_id = tx.transaction_id().to_string();
    tx.commit_projection().unwrap();
    tx.activate().unwrap();
    tx.finalize(&json!({"pid": 7, "release": "0.1.0"})).unwrap();
    let installed = records::read_installed(&ctx).unwrap().unwrap();
    assert_eq!(records::require_version(&installed).unwrap(), "0.1.0");
    let selection = generation::read(&ctx).unwrap().unwrap();
    assert_eq!(selection.active, transaction_id);
    assert!(
        std::fs::symlink_metadata(encoded::fs_path(std::path::Path::new(&ctx.command))).is_ok()
    );
    assert!(records::status(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let mut tx = begin(&ctx, artifact("0.1.0")).unwrap();
    let transaction_id = tx.transaction_id().to_string();
    tx.commit_projection().unwrap();
    tx.activate().unwrap();
    tx.rollback().unwrap();
    assert!(records::read_installed(&ctx).unwrap().is_none());
    assert!(generation::read(&ctx).unwrap().is_none());
    assert!(records::status(&ctx).unwrap().is_none());
    assert!(
        std::fs::symlink_metadata(encoded::fs_path(
            &std::path::Path::new(&ctx.install_dir)
                .join("generations")
                .join(transaction_id)
        ))
        .is_err()
    );
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn transaction_accessors_expose_the_committed_identity() {
    let ctx = temp_context();
    let tx = begin(&ctx, artifact("0.1.0")).unwrap();
    assert_eq!(tx.release(), "0.1.0");
    assert_eq!(tx.receipt_sha256().len(), 64);
    assert!(tx.fresh());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn upgrade_rollback_restores_the_active_generation_context() {
    let ctx = temp_context();
    let mut first = begin(&ctx, artifact("0.1.0")).unwrap();
    let first_id = first.transaction_id().to_string();
    first.commit_projection().unwrap();
    first.activate().unwrap();
    first
        .finalize(&json!({"pid": 7, "release": "0.1.0"}))
        .unwrap();

    let mut second = begin(&ctx, artifact("0.1.1")).unwrap();
    second.commit_projection().unwrap();
    second.activate().unwrap();
    second.rollback().unwrap();
    let selected = generation::selected_context(&ctx).unwrap().unwrap();
    assert_eq!(
        selected.executable,
        generation::context(&ctx, &first_id).unwrap().executable
    );
    assert_eq!(
        records::require_version(&records::read_installed(&ctx).unwrap().unwrap()).unwrap(),
        "0.1.0"
    );
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn recover_restores_installed_state_after_activated_record_write() {
    let ctx = temp_context();
    let mut first = begin(&ctx, artifact("0.1.0")).unwrap();
    first.commit_projection().unwrap();
    first.activate().unwrap();
    first
        .finalize(&json!({"pid": 7, "release": "0.1.0"}))
        .unwrap();

    let mut second = begin(&ctx, artifact("0.1.1")).unwrap();
    second.commit_projection().unwrap();
    second.activate().unwrap();
    let installed = json!({
        "schema_version": records::INSTALLED_RELEASE_STATE_SCHEMA,
        "version": "0.1.1",
        "receipt_sha256": second.receipt_sha256(),
        "transaction_id": second.transaction_id(),
        "command": ctx.command,
        "runtime": {"pid": 8, "release": "0.1.1"},
    });
    let encoded = serving_digest::canonical_json(installed).unwrap();
    owned_files::write_bytes(&records::installed_path(&ctx), &encoded, 0o600, None).unwrap();
    completion::recover(&ctx).unwrap();
    assert_eq!(
        records::require_version(&records::read_installed(&ctx).unwrap().unwrap()).unwrap(),
        "0.1.0"
    );
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn recover_cleans_a_partial_prepared_generation() {
    let ctx = temp_context();
    let art = artifact("0.1.0");
    let content = art.files[0].content.clone();
    let tx = begin(&ctx, art).unwrap();
    let candidate = tx.context().unwrap();
    std::fs::create_dir_all(
        std::path::Path::new(&candidate.executable)
            .parent()
            .unwrap(),
    )
    .unwrap();
    std::fs::write(&candidate.executable, content).unwrap();
    completion::recover(&ctx).unwrap();
    assert!(
        std::fs::symlink_metadata(encoded::fs_path(
            &std::path::Path::new(&ctx.install_dir)
                .join("generations")
                .join(tx.transaction_id())
        ))
        .is_err()
    );
    assert!(records::status(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

fn rewrite_journal(
    ctx: &InstallationContext,
    state: &str,
    files: Option<Map<String, Value>>,
    snapshot_sha256: Option<String>,
) {
    let journal = records::read_journal(ctx).unwrap();
    let text = |key: &str| journal.get(key).and_then(Value::as_str).map(str::to_string);
    records::write_journal(
        ctx,
        records::JournalWrite {
            transaction_id: text("transaction_id").unwrap(),
            version: text("version").unwrap(),
            receipt_sha256: text("receipt_sha256").unwrap(),
            state: state.to_string(),
            fresh: journal.get("fresh").and_then(Value::as_bool).unwrap(),
            previous_generation: text("previous_generation"),
            previous_predecessor: text("previous_predecessor"),
            phase: None,
            reason: None,
            files,
            snapshot_sha256,
        },
    )
    .unwrap();
}

#[test]
fn upgrade_finalize_keeps_one_active_and_one_retained_predecessor() {
    let ctx = temp_context();
    let mut first = begin(&ctx, artifact("0.1.0")).unwrap();
    let first_id = first.transaction_id().to_string();
    first.commit_projection().unwrap();
    first.activate().unwrap();
    first
        .finalize(&json!({"pid": 7, "release": "0.1.0"}))
        .unwrap();
    let mut second = begin(&ctx, artifact("0.1.1")).unwrap();
    let second_id = second.transaction_id().to_string();
    second.commit_projection().unwrap();
    second.activate().unwrap();
    second
        .finalize(&json!({"pid": 8, "release": "0.1.1"}))
        .unwrap();
    let selection = generation::read(&ctx).unwrap().unwrap();
    assert_eq!(selection.active, second_id);
    assert_eq!(selection.predecessor.as_deref(), Some(first_id.as_str()));
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn recover_resolves_materialized_activated_required_and_terminal_states() {
    let ctx = temp_context();
    let mut first = begin(&ctx, artifact("0.1.0")).unwrap();
    let first_id = first.transaction_id().to_string();
    first.commit_projection().unwrap();
    first.activate().unwrap();
    first
        .finalize(&json!({"pid": 7, "release": "0.1.0"}))
        .unwrap();
    let mut second = begin(&ctx, artifact("0.1.1")).unwrap();
    second.commit_projection().unwrap();
    completion::recover(&ctx).unwrap();
    assert_eq!(generation::read(&ctx).unwrap().unwrap().active, first_id);
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let mut tx = begin(&ctx, artifact("0.1.0")).unwrap();
    tx.commit_projection().unwrap();
    tx.activate().unwrap();
    tx.preserve_for_recovery("test").unwrap();
    completion::recover(&ctx).unwrap();
    assert!(generation::read(&ctx).unwrap().is_none());
    assert!(records::read_installed(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let mut tx = begin(&ctx, artifact("0.1.0")).unwrap();
    let tx_id = tx.transaction_id().to_string();
    tx.commit_projection().unwrap();
    tx.activate().unwrap();
    let snapshot = records::read_journal(&ctx)
        .unwrap()
        .get("snapshot_sha256")
        .cloned();
    let text = snapshot.and_then(|value| value.as_str().map(str::to_string));
    rewrite_journal(&ctx, "finalized", None, text);
    completion::recover(&ctx).unwrap();
    assert_eq!(generation::read(&ctx).unwrap().unwrap().active, tx_id);
    assert!(records::status(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let tx = begin(&ctx, artifact("0.1.0")).unwrap();
    let tx_id = tx.transaction_id().to_string();
    let files = records::read_journal(&ctx)
        .unwrap()
        .get("files")
        .and_then(Value::as_object)
        .cloned();
    rewrite_journal(&ctx, "rolled_back", files, None);
    completion::recover(&ctx).unwrap();
    assert!(records::status(&ctx).unwrap().is_none());
    let _ = tx_id;
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let _tx = begin(&ctx, artifact("0.1.0")).unwrap();
    rewrite_journal(&ctx, "closed", None, None);
    completion::recover(&ctx).unwrap();
    assert!(records::status(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    std::fs::create_dir_all(&ctx.install_dir).unwrap();
    let state_path =
        std::path::Path::new(&ctx.install_dir).join(inventory::INSTALLED_RELEASE_STATE_FILENAME);
    std::fs::write(&state_path, b"x").unwrap();
    let digest = serving_digest::sha256_file(&state_path).unwrap();
    let mut files = Map::new();
    files.insert(
        inventory::INSTALLED_RELEASE_STATE_FILENAME.to_string(),
        Value::String(digest),
    );
    records::write_journal(
        &ctx,
        records::JournalWrite {
            transaction_id: encoded::uuid_hex32(),
            version: "0.1.0".to_string(),
            receipt_sha256: "a".repeat(64),
            state: "purged".to_string(),
            fresh: false,
            previous_generation: None,
            previous_predecessor: None,
            phase: None,
            reason: None,
            files: Some(files),
            snapshot_sha256: None,
        },
    )
    .unwrap();
    completion::recover(&ctx).unwrap();
    assert!(
        std::fs::symlink_metadata(encoded::fs_path(std::path::Path::new(&ctx.install_dir)))
            .is_err()
    );
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn recover_preserves_invalid_journal_evidence() {
    let ctx = temp_context();
    let _tx = begin(&ctx, artifact("0.1.0")).unwrap();
    let path = records::journal_path(&ctx);
    std::fs::write(&path, b"not a journal").unwrap();
    assert!(completion::recover(&ctx).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"not a journal");
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}
