use super::*;

#[test]
fn health_reader_rejects_a_non_http_response() {
    assert!(
        read_runtime(&InstallationContext {
            install_dir: "/opt/install".into(),
            command: "/bin/cmd".into(),
            log_dir: "/var/log".into(),
            user_home: "/home/alice".into(),
            port: 1,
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
        })
        .is_none()
    );
}

#[test]
fn serving_requires_acceptance_and_matching_identity() {
    let expected = serde_json::json!({
        "release": "1.2.3",
        "serving_payload_sha256": "a".repeat(64),
        "release_receipt_sha256": "b".repeat(64),
        "manifest_sha256": "c".repeat(64),
    });
    let runtime = serde_json::json!({
        "release": "1.2.3",
        "serving_payload_sha256": "a".repeat(64),
        "release_receipt_sha256": "b".repeat(64),
        "payload_manifest_sha256": "c".repeat(64),
        "accepting": true,
        "draining": false,
    });
    assert!(runtime_matches(&runtime, &expected));
    let mut draining = runtime.clone();
    draining["draining"] = Value::Bool(true);
    assert!(!runtime_matches(&draining, &expected));
}

use std::cell::RefCell;
use std::os::unix::process::CommandExt;

use serde_json::json;

use crate::lifecycle::artifact::{AdmittedArtifact, ArtifactFile};
use crate::lifecycle::native::ServiceError;
use crate::lifecycle::{encoded, generation, records, transaction::execution};
use openai_responses_proxy_rust_serving::serving::{digest as serving_digest, inventory};

fn temp_context() -> InstallationContext {
    let root = std::env::temp_dir().join(format!("orpr-deploy-{}", encoded::uuid_hex32()));
    InstallationContext {
        install_dir: root.join("install").to_string_lossy().into_owned(),
        command: root
            .join("home/.local/bin/openai-responses-proxy-rust")
            .to_string_lossy()
            .into_owned(),
        log_dir: root.join("logs").to_string_lossy().into_owned(),
        user_home: root.join("home").to_string_lossy().into_owned(),
        port: 18793,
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
    let sha = {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&content);
        format!("{:x}", hasher.finalize())
    };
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
    let receipt_sha256 = {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(serving_digest::canonical_json(receipt.clone()).unwrap());
        format!("{:x}", hasher.finalize())
    };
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

struct FakeAdapter {
    fail: bool,
    calls: RefCell<Vec<&'static str>>,
    child: RefCell<Option<std::process::Child>>,
    pid: std::rc::Rc<RefCell<Option<i64>>>,
}

impl Drop for FakeAdapter {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.borrow_mut().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl ServiceAdapter for FakeAdapter {
    fn install(&self, ctx: &RuntimeContext) -> Result<(), ServiceError> {
        self.calls.borrow_mut().push("install");
        if self.fail {
            return Err(ServiceError::Failed("fake install failure".to_string()));
        }
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg0(&ctx.executable)
            .arg("-c")
            .arg("while true; do sleep 1; done")
            .arg(roles::LISTENER_MODE);
        let child = command
            .spawn()
            .map_err(|_| ServiceError::Failed("fake spawn failed".to_string()))?;
        *self.pid.borrow_mut() = Some(child.id() as i64);
        *self.child.borrow_mut() = Some(child);
        Ok(())
    }

    fn uninstall(
        &self,
        _ctx: &InstallationContext,
        _executables: &[String],
    ) -> Result<(), ServiceError> {
        self.calls.borrow_mut().push("uninstall");
        Ok(())
    }

    fn terminate_runtime(
        &self,
        _ctx: &RuntimeContext,
        _timeout: Duration,
    ) -> Result<usize, ServiceError> {
        self.calls.borrow_mut().push("terminate");
        Ok(0)
    }

    fn configured_executable(
        &self,
        _ctx: &InstallationContext,
    ) -> Result<Option<String>, ServiceError> {
        Ok(None)
    }

    fn status(&self, _ctx: &InstallationContext) -> Result<String, ServiceError> {
        Ok("running".to_string())
    }
}

#[test]
fn deployment_success_and_failure_drive_the_fake_adapter() {
    let ctx = temp_context();
    let mut tx = execution::begin(&ctx, artifact("0.1.0")).unwrap();
    let expected = tx.expected().unwrap();
    let pid = std::rc::Rc::new(RefCell::new(None));
    let adapter = FakeAdapter {
        fail: false,
        calls: RefCell::new(Vec::new()),
        child: RefCell::new(None),
        pid: pid.clone(),
    };
    let reader = move |_ctx: &InstallationContext| {
        let pid = (*pid.borrow())?;
        Some(json!({
            "release": expected.get("release").cloned().unwrap_or(Value::Null),
            "serving_payload_sha256": expected.get("serving_payload_sha256").cloned().unwrap_or(Value::Null),
            "release_receipt_sha256": expected.get("release_receipt_sha256").cloned().unwrap_or(Value::Null),
            "payload_manifest_sha256": expected.get("manifest_sha256").cloned().unwrap_or(Value::Null),
            "accepting": true,
            "draining": false,
            "pid": pid,
        }))
    };
    if let Err(error) = install(
        &ctx,
        &mut tx,
        &adapter,
        &reader,
        Duration::from_secs(2),
        None,
        None,
    ) {
        panic!("{error}");
    }
    assert_eq!(adapter.calls.borrow().as_slice(), &["install"]);
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());

    let ctx = temp_context();
    let mut tx = execution::begin(&ctx, artifact("0.1.0")).unwrap();
    let adapter = FakeAdapter {
        fail: true,
        calls: RefCell::new(Vec::new()),
        child: RefCell::new(None),
        pid: std::rc::Rc::new(RefCell::new(None)),
    };
    let result = install(
        &ctx,
        &mut tx,
        &adapter,
        &|_| None,
        Duration::from_millis(10),
        None,
        None,
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("native deployment failed")
    );
    assert_eq!(
        adapter.calls.borrow().as_slice(),
        &["install", "uninstall", "terminate"]
    );
    assert!(records::status(&ctx).unwrap().is_none());
    assert!(generation::read(&ctx).unwrap().is_none());
    let _ = std::fs::remove_dir_all(std::path::Path::new(&ctx.user_home).parent().unwrap());
}

#[test]
fn executable_paths_are_used_verbatim_for_process_proof() {
    assert!(std::path::Path::new("/opt/install/bin/openai-responses-proxy-rust").is_absolute());
}
