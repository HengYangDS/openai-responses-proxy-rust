use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(crate) const VERSION: &str = include_str!("../../../../../VERSION");

/// Generous harness timeout so scheduling delays under parallel tests do not close a connection.
const HARNESS_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) struct ListenerGuard(pub(crate) Child);

impl Drop for ListenerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn spawn_listener(binary: &Path) -> ListenerGuard {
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

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn write_canonical_config(root: &Path, install_dir: &Path, log_dir: &Path, port: u16) {
    let config: BTreeMap<&str, Value> = BTreeMap::from([
        ("catalog_max_bytes", json!(8388608)),
        ("catalog_timeout", json!(30.0)),
        ("install_dir", json!(install_dir.to_string_lossy())),
        ("log_dir", json!(log_dir.to_string_lossy())),
        ("port", json!(port)),
        ("proxy_log_backup_count", json!(3)),
        ("proxy_log_max_bytes", json!(4194304)),
        ("request_body_max_bytes", json!(16777216)),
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

pub(crate) fn installed_fixture(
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

pub(crate) fn connect_loopback(port: u16) -> TcpStream {
    let deadline = Instant::now() + HARNESS_TIMEOUT;
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return stream,
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => panic!("listener is unreachable: {error}"),
        }
    }
}

pub(crate) fn request(port: u16, path: &str) -> String {
    String::from_utf8_lossy(&request_raw(port, "GET", path, &[], &[])).into_owned()
}

pub(crate) fn request_raw(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let mut stream = connect_loopback(port);
    stream.set_read_timeout(Some(HARNESS_TIMEOUT)).unwrap();
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let mut message = head.into_bytes();
    message.extend_from_slice(body);
    stream.write_all(&message).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    raw
}

pub(crate) struct TestResponse {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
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

pub(crate) fn parse_response(raw: &[u8]) -> TestResponse {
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

pub(crate) fn mock_upstream() -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        while !stop_thread.load(Ordering::SeqCst) {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(HARNESS_TIMEOUT));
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
            let incomplete_requested = headers
                .iter()
                .any(|(name, value)| name == "x-test-incomplete" && value == "1");
            let response_failed_requested = headers
                .iter()
                .any(|(name, value)| name == "x-test-response-failed" && value == "1");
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
            } else if response_failed_requested {
                let payload =
                    br#"{"error":{"message":"response failed","type":"server_error","code":"response_failed"}}"#;
                let head = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload);
            } else if String::from_utf8_lossy(&body).contains("encrypted_content") {
                let payload = br#"{"error":{"message":"invalid encrypted content","type":"invalid_request_error","code":"invalid_encrypted_content"}}"#;
                let head = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
            } else if incomplete_requested {
                let payload = br#"{"id":"resp_1","status":"incomplete","output":[]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload);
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

pub(crate) fn try_wait_for_health(port: u16, child: &mut Child) -> Result<String, String> {
    let deadline = Instant::now() + HARNESS_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Err(format!("listener exited early with {status}"));
        }
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(_) => {
                if let Some(status) = child.try_wait().unwrap() {
                    return Err(format!("listener exited early with {status}"));
                }
                return Ok(request(port, "/healthz"));
            }
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(format!("listener did not start: {error}")),
        }
    }
}

pub(crate) fn start_listener(base: &Path) -> (u16, std::path::PathBuf, ListenerGuard) {
    start_listener_configured(base, |_| {})
}

pub(crate) fn start_listener_configured(
    base: &Path,
    configure: impl Fn(&Path),
) -> (u16, std::path::PathBuf, ListenerGuard) {
    let mut last = String::new();
    for _ in 0..5 {
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let (root, _, _) = installed_fixture(base, port);
        configure(&root);
        let mut child = spawn_listener(&root.join("bin/openai-responses-proxy-rust"));
        match try_wait_for_health(port, &mut child.0) {
            Ok(_) => return (port, root, child),
            Err(message) => {
                last = message;
                drop(child);
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    panic!("listener did not start after retries: {last}");
}
