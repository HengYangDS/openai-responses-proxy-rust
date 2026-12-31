use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn isolated_binary(root: &Path, arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_openai-responses-proxy-rust"))
        .args(arguments)
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .env("OPENAI_RESPONSES_PROXY_RUST_HOME", root.join("install"))
        .env("OPENAI_RESPONSES_PROXY_RUST_STATE_HOME", root.join("state"))
        .output()
        .expect("binary runs")
}

fn isolated_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "orpr-cli-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn status_reports_not_installed_for_an_empty_home() {
    let root = isolated_root("status");
    let output = isolated_binary(&root, &["status", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["state"], "not_installed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn install_refuses_missing_asset_and_trust_anchor_paths() {
    let root = isolated_root("install");
    let missing = root.join("missing");
    let output = isolated_binary(
        &root,
        &[
            "install",
            "--asset",
            missing.to_str().unwrap(),
            "--trust-anchor",
            missing.to_str().unwrap(),
            "--json",
        ],
    );
    assert!(!output.status.success());
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        combined.contains("native release archive is unavailable"),
        "{combined}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn doctor_reports_the_missing_installation_and_fails() {
    let root = isolated_root("doctor");
    let output = isolated_binary(&root, &["doctor", "--json"]);
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["state"], "not_installed");
    assert_eq!(value["checks"]["installation"]["status"], "failed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn uninstall_reports_not_installed_for_an_empty_home() {
    let root = isolated_root("uninstall");
    let output = isolated_binary(&root, &["uninstall", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["state"], "not_installed");
    assert_eq!(value["stopped"], 0);
    assert_eq!(value["command_removed"], false);
    let _ = std::fs::remove_dir_all(&root);
}
