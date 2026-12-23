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
    let root = std::env::temp_dir().join(format!("orpr-tx-{}", py::uuid_hex32()));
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
    assert!(std::fs::symlink_metadata(py::fs_path(std::path::Path::new(&ctx.command))).is_ok());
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
        std::fs::symlink_metadata(py::fs_path(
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
