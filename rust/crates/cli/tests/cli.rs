use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use openai_responses_proxy_rust_cli::PUBLIC_COMMANDS;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const VERSION: &str = include_str!("../../../../VERSION");

fn binary(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_openai-responses-proxy-rust"))
        .args(arguments)
        .output()
        .expect("binary runs")
}

struct ListenerGuard(Child);

impl Drop for ListenerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_listener(binary: &Path) -> ListenerGuard {
    ListenerGuard(
        Command::new(binary)
            .arg("--internal-listener")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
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

#[test]
fn unknown_command_fails_with_usage() {
    let output = binary(&["bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("unknown command: bogus")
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
    let executable = root.join("bin/openai-responses-proxy-rust");
    std::fs::copy(
        env!("CARGO_BIN_EXE_openai-responses-proxy-rust"),
        &executable,
    )
    .unwrap();
    let bytes = std::fs::read(&executable).unwrap();
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let path = "bin/openai-responses-proxy-rust";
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
    String::from_utf8_lossy(&request_raw(port, "GET", path, &[], &[])).into_owned()
}

fn request_raw(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    raw
}

struct TestResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let line_end = data
            .windows(2)
            .position(|window| window == b"\r\n")
            .expect("chunk line");
        let size =
            usize::from_str_radix(std::str::from_utf8(&data[..line_end]).unwrap().trim(), 16)
                .unwrap();
        data = &data[line_end + 2..];
        if size == 0 {
            return out;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

fn parse_response(raw: &[u8]) -> TestResponse {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("response headers");
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let chunked = headers.iter().any(|(name, value)| {
        name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked")
    });
    let body = &raw[split + 4..];
    TestResponse {
        status,
        headers,
        body: if chunked {
            decode_chunked(body)
        } else {
            body.to_vec()
        },
    }
}

fn mock_upstream() -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while !stop_thread.load(Ordering::SeqCst) && Instant::now() < deadline {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let Ok(clone) = stream.try_clone() else {
                continue;
            };
            let mut reader = BufReader::new(clone);
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut content_length = 0usize;
            let mut headers = Vec::new();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 {
                    break;
                }
                if header == "\r\n" || header == "\n" {
                    break;
                }
                if let Some((name, value)) = header.trim_end().split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        content_length = value.trim().parse().unwrap_or(0);
                    }
                    headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
                }
            }
            let mut body = vec![0u8; content_length];
            if content_length > 0 {
                let _ = reader.read_exact(&mut body);
            }
            seen.push(format!(
                "{} {}",
                line.trim(),
                String::from_utf8_lossy(&body)
            ));
            let stream_requested = headers
                .iter()
                .any(|(name, value)| name == "x-test-stream" && value == "1");
            if line.contains("/v1/models?fail=1") {
                let payload = br#"{"error":{"message":"overloaded","type":"server_error"}}"#;
                let head = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload);
            } else if line.contains("/v1/models") {
                let payload = br#"{"object":"list","data":[]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload);
            } else if stream_requested {
                let events = [
                    "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_2\",\"status\":\"in_progress\"}}\n\n",
                    "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_2\",\"status\":\"completed\",\"output\":[]}}\n\n",
                ];
                let mut out = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
                for event in events {
                    out.extend_from_slice(format!("{:X}\r\n{event}\r\n", event.len()).as_bytes());
                }
                out.extend_from_slice(b"0\r\n\r\n");
                let _ = stream.write_all(&out);
            } else {
                let payload = br#"{"id":"resp_1","status":"completed","output":[]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload);
            }
            let _ = stream.flush();
        }
        seen
    });
    (port, stop, handle)
}

#[test]
fn relay_uses_real_upstream_for_catalog_json_and_sse() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-rust-relay-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let (upstream_port, stop_upstream, upstream_thread) = mock_upstream();
    let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let (root, _, _) = installed_fixture(&base, port);
    let mut child = spawn_listener(&root.join("bin/openai-responses-proxy-rust"));
    let _ = wait_for_health(port, &mut child.0);
    let authority = format!("127.0.0.1:{upstream_port}");
    let catalog_path = format!("/http/{authority}/v1/models");
    let catalog = parse_response(&request_raw(port, "GET", &catalog_path, &[], &[]));
    assert_eq!(catalog.status, 200);
    assert_eq!(catalog.body, br#"{"object":"list","data":[]}"#);
    let failed = parse_response(&request_raw(
        port,
        "GET",
        &format!("/http/{authority}/v1/models?fail=1"),
        &[],
        &[],
    ));
    assert_eq!(failed.status, 503);
    assert_eq!(
        failed.body,
        br#"{"error":{"message":"overloaded","type":"server_error"}}"#
    );
    let responses_path = format!("/http/{authority}/v1/responses");
    let body = br#"{"model":"gpt-5","input":"hi"}"#;
    let json = parse_response(&request_raw(
        port,
        "POST",
        &responses_path,
        &[("Content-Type", "application/json")],
        body,
    ));
    assert_eq!(json.status, 200);
    assert_eq!(
        json.body,
        br#"{"id":"resp_1","status":"completed","output":[]}"#
    );
    let streamed = parse_response(&request_raw(
        port,
        "POST",
        &responses_path,
        &[("Content-Type", "application/json"), ("X-Test-Stream", "1")],
        body,
    ));
    assert_eq!(streamed.status, 200);
    assert!(streamed.headers.iter().any(|(name, value)| {
        name == "content-type" && value.to_ascii_lowercase().contains("text/event-stream")
    }));
    let streamed_text = String::from_utf8_lossy(&streamed.body);
    assert!(
        streamed_text.contains("response.created"),
        "{streamed_text}"
    );
    assert!(
        streamed_text.contains("response.completed"),
        "{streamed_text}"
    );
    stop_upstream.store(true, Ordering::SeqCst);
    let seen = upstream_thread.join().unwrap();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert_eq!(seen[0], "GET /v1/models HTTP/1.1 ");
    assert!(seen[1].starts_with("GET /v1/models?fail=1"), "{seen:?}");
    assert!(seen[2].starts_with("POST /v1/responses"), "{seen:?}");
    assert!(seen[2].contains("\"store\":false"), "{seen:?}");
    assert!(seen[3].starts_with("POST /v1/responses"), "{seen:?}");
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
        "openai-responses-proxy-rust-listener-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let (root, _, _) = installed_fixture(&base, port);
    let mut child = spawn_listener(&root.join("bin/openai-responses-proxy-rust"));
    let raw = wait_for_health(port, &mut child.0);
    let missing = request(port, "/rust-anything-missing");
    drop(child);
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

#[test]
fn configured_request_body_limit_rejects_oversized_requests() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-rust-body-limit-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let (upstream_port, stop_upstream, upstream_thread) = mock_upstream();
    let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let (root, _, _) = installed_fixture(&base, port);
    let config_path = root.join("runtime-config.json");
    let mut config: BTreeMap<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
    config.insert("request_body_max_bytes".to_string(), json!(4096));
    let mut text = serde_json::to_string(&config).unwrap();
    text.push('\n');
    std::fs::write(&config_path, text).unwrap();
    let mut child = spawn_listener(&root.join("bin/openai-responses-proxy-rust"));
    let _ = wait_for_health(port, &mut child.0);
    let authority = format!("127.0.0.1:{upstream_port}");
    let body = vec![b' '; 5000];
    let refused = parse_response(&request_raw(
        port,
        "POST",
        &format!("/http/{authority}/v1/responses"),
        &[("Content-Type", "application/json")],
        &body,
    ));
    stop_upstream.store(true, Ordering::SeqCst);
    let seen = upstream_thread.join().unwrap();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(refused.status, 413);
    let text = String::from_utf8_lossy(&refused.body);
    assert!(text.contains("request_body_rejected"), "{text}");
    assert!(text.contains("request_body_too_large"), "{text}");
    assert!(seen.is_empty(), "{seen:?}");
}
