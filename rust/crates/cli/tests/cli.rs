use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use openai_responses_proxy_cli::PUBLIC_COMMANDS;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const VERSION: &str = include_str!("../../../../VERSION");

fn binary(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_openai-responses-proxy"))
        .args(arguments)
        .output()
        .expect("binary runs")
}

#[test]
fn version_reports_product_identity_and_version_file() {
    let output = binary(&["--version"]);
    assert!(output.status.success());
    let expected = format!("{}\n", VERSION.trim());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn help_lists_every_public_command() {
    let output = binary(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for command in PUBLIC_COMMANDS {
        assert!(
            stdout.contains(&format!("│ {command}")),
            "help is missing {command}"
        );
    }
}

#[test]
fn unknown_arguments_fail_with_usage() {
    let output = binary(&["--unknown"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Unknown option: --unknown.")
    );
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn write_canonical_config(root: &Path, install_dir: &Path, log_dir: &Path, port: u16) {
    let config: BTreeMap<&str, Value> = BTreeMap::from([
        ("catalog_max_bytes", json!(8388608)),
        ("catalog_timeout", json!(30.0)),
        ("install_dir", json!(install_dir.to_string_lossy())),
        ("log_dir", json!(log_dir.to_string_lossy())),
        ("port", json!(port)),
        ("proxy_log_backup_count", json!(3)),
        ("proxy_log_max_bytes", json!(4194304)),
        ("request_body_max_bytes", json!(67108864)),
        ("request_body_timeout", json!(30.0)),
        ("response_failed_compaction_budget", json!(524288)),
        ("response_failed_max_stages", json!(3)),
        ("schema_version", json!(1)),
        ("sse_buffer_max_bytes", json!(67108864)),
        ("upstream_read_timeout", json!(240.0)),
        ("upstream_timeout", json!(900.0)),
        ("watchdog_interval", json!(15.0)),
        ("watchdog_log_backup_count", json!(2)),
        ("watchdog_log_max_bytes", json!(524288)),
        ("watchdog_max_backoff", json!(120.0)),
    ]);
    let mut text = serde_json::to_string(&config).unwrap();
    text.push('\n');
    std::fs::write(root.join("runtime-config.json"), text).unwrap();
}

fn installed_fixture(
    base: &Path,
    port: u16,
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let install = base.join("install");
    let log_dir = base.join("logs");
    let root = install.join("generations").join("a".repeat(32));
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(&log_dir).unwrap();
    let executable = root.join("bin/openai-responses-proxy");
    std::fs::copy(env!("CARGO_BIN_EXE_openai-responses-proxy"), &executable).unwrap();
    let bytes = std::fs::read(&executable).unwrap();
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let path = "bin/openai-responses-proxy";
    let mut aggregate = Sha256::new();
    aggregate.update((path.len() as u64).to_be_bytes());
    aggregate.update(path.as_bytes());
    aggregate.update((digest.len() as u64).to_be_bytes());
    aggregate.update(digest);
    let manifest = json!({
        "schema_version": 3,
        "release": VERSION.trim(),
        "serving_payload_sha256": hex_lower(&aggregate.finalize()),
        "release_receipt_sha256": "0".repeat(64),
        "serving_files": {path: hex_lower(&digest)},
        "files": {path: hex_lower(&digest)},
    });
    std::fs::write(
        root.join("payload-manifest.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
    write_canonical_config(&root, &install, &log_dir, port);
    (root, install, log_dir)
}

fn request(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw
}

fn wait_for_health(port: u16, child: &mut Child) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            panic!("listener exited early with {status}");
        }
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(_) => return request(port, "/healthz"),
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => panic!("listener did not start: {error}"),
        }
    }
}

#[test]
fn internal_listener_boots_from_an_installed_payload_and_answers_healthz() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-listener-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let (root, _, _) = installed_fixture(&base, port);
    let mut child = Command::new(root.join("bin/openai-responses-proxy"))
        .arg("--internal-listener")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .spawn()
        .unwrap();
    let raw = wait_for_health(port, &mut child);
    let missing = request(port, "/rust-anything-missing");
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&base);
    assert!(raw.starts_with("HTTP/1.1 200 OK\r\n"), "{raw}");
    assert!(raw.contains("\"handoff_protocol_version\":2"), "{raw}");
    assert!(
        raw.contains(&format!("\"release\":\"{}\"", VERSION.trim())),
        "{raw}"
    );
    assert!(
        missing.starts_with("HTTP/1.1 404 Not Found\r\n"),
        "{missing}"
    );
    assert!(missing.contains("upstream_route_invalid"), "{missing}");
}
