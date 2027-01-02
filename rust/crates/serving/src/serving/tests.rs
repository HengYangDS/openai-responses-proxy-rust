use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::server::{self, MAX_CONNECTIONS};
use super::transport::{LineRead, read_line_bounded};
use super::{control, digest, identity, inventory};

#[test]
fn canonical_json_sorts_nested_keys_and_formats_encoded_values() {
    let encoded = digest::canonical_json(json!({"b": 1, "a": [true, null, {"z": "é"}]})).unwrap();
    assert_eq!(
        String::from_utf8(encoded).unwrap(),
        "{\"a\":[true,null,{\"z\":\"é\"}],\"b\":1}\n"
    );
    let encoded = digest::canonical_json(json!({"f": 1e21, "neg": -7})).unwrap();
    assert_eq!(
        String::from_utf8(encoded).unwrap(),
        "{\"f\":1e+21,\"neg\":-7}\n"
    );
    assert!(digest::canonical_json(json!([1, 2])).is_err());
    assert!(digest::canonical_json(json!({"$object": "Thing", "attrs": {}})).is_err());
}

#[test]
fn aggregate_digests_follow_sorted_length_delimited_entries() {
    assert_eq!(
        digest::aggregate_file_digests_sha256(json!({})).unwrap(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let value = digest::aggregate_file_digests_sha256(
        json!({"bin/b": "2".repeat(64), "bin/a": "1".repeat(64)}),
    )
    .unwrap();
    assert_eq!(
        value,
        "b54846a0dab386eb01a08eb176c8ed7337ec05dc1a9b1649147c24805d4bd6d8"
    );
    assert!(digest::aggregate_file_digests_sha256(json!({"a": "bad"})).is_err());
}

#[test]
fn sha256_file_hashes_content_and_reports_missing_paths() {
    let path = std::env::temp_dir().join(format!("serving-test-{}.txt", std::process::id()));
    std::fs::write(&path, b"hello\n").unwrap();
    assert_eq!(
        digest::sha256_file(&path).unwrap(),
        "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03"
    );
    std::fs::remove_file(&path).unwrap();
    let missing = std::env::temp_dir().join("serving-test-missing-path");
    let error = digest::sha256_file(&missing).unwrap_err();
    assert!(error.to_string().contains("\"IoError\""));
}

#[test]
fn sha256_and_generation_names_check_canonical_hex() {
    let digest = "a".repeat(64);
    assert!(digest::is_sha256(&Value::String(digest.clone())));
    assert!(!digest::is_sha256(&Value::String("A".repeat(64))));
    assert!(!digest::is_sha256(&Value::String("a".repeat(63))));
    let generation = "a".repeat(32);
    assert!(identity::is_payload_generation_name(&Value::String(
        generation.clone()
    )));
    assert_eq!(
        identity::require_payload_generation_name(&Value::String(generation)).unwrap(),
        "a".repeat(32)
    );
    assert!(identity::require_payload_generation_name(&Value::String("A".repeat(32))).is_err());
}

#[test]
fn runtime_payload_matches_maps_manifest_field_names_and_none() {
    let runtime = json!({
        "release": "8.0.11",
        "serving_payload_sha256": "a",
        "release_receipt_sha256": "b",
        "payload_manifest_sha256": "c",
    });
    let expected = json!({
        "release": "8.0.11",
        "serving_payload_sha256": "a",
        "release_receipt_sha256": "b",
        "manifest_sha256": "c",
    });
    assert!(identity::runtime_payload_matches(&runtime, &expected).unwrap());
    assert!(identity::runtime_payload_matches(&json!({}), &json!({"release": null})).unwrap());
    let error = identity::runtime_payload_matches(&json!(0), &json!({})).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("value of type 'integer' has no attribute 'get'")
    );
}

#[test]
fn inventory_rules_match_the_bundle_membership() {
    assert!(inventory::is_runtime_file(
        "bin/openai-responses-proxy-rust"
    ));
    assert!(inventory::is_runtime_file("bin/nested/tool"));
    assert!(!inventory::is_runtime_file("bin/"));
    assert!(!inventory::is_runtime_file("bin/../x"));
    assert!(!inventory::is_runtime_file("bin/a\\b"));
    assert_eq!(
        inventory::installed_executable("/opt/app"),
        "/opt/app/bin/openai-responses-proxy-rust"
    );
    assert_eq!(
        inventory::installed_executable(""),
        "bin/openai-responses-proxy-rust"
    );
    let missing =
        inventory::validated_serving_payload_sha256(json!({"bin/helper": "0".repeat(64)}));
    assert!(missing.is_err());
}

#[test]
fn bounded_line_reader_accepts_lines_at_the_limit_and_rejects_longer() {
    let mut reader = BufReader::new(&b"abc\nlonger-than-four\nxy"[..]);
    let mut line = Vec::new();
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 4).unwrap(),
        LineRead::Line
    );
    assert_eq!(line, b"abc\n");
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 4).unwrap(),
        LineRead::TooLong
    );
    assert!(line.is_empty());
    let mut reader = BufReader::new(&b"abcd\n"[..]);
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 5).unwrap(),
        LineRead::Line
    );
    assert_eq!(line, b"abcd\n");
}

#[test]
fn bounded_line_reader_reports_partial_final_line_and_eof() {
    let mut reader = BufReader::new(&b"one\ntwo\n"[..]);
    let mut line = Vec::new();
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 8).unwrap(),
        LineRead::Line
    );
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 8).unwrap(),
        LineRead::Line
    );
    assert_eq!(line, b"two\n");
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 8).unwrap(),
        LineRead::Eof
    );
    let mut reader = BufReader::new(&b"tail"[..]);
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 8).unwrap(),
        LineRead::Line
    );
    assert_eq!(line, b"tail");
}

#[test]
fn bounded_line_reader_counts_bytes_across_buffer_refills() {
    let mut reader = BufReader::with_capacity(2, &b"abcd\ne\n"[..]);
    let mut line = Vec::new();
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 4).unwrap(),
        LineRead::TooLong
    );
    assert!(line.is_empty());
    let mut reader = BufReader::with_capacity(2, &b"abcd"[..]);
    assert_eq!(
        read_line_bounded(&mut reader, &mut line, 4).unwrap(),
        LineRead::Line
    );
    assert_eq!(line, b"abcd");
}

fn test_server() -> Arc<server::ResilientProxyServer> {
    Arc::new(
        server::ResilientProxyServer::new(
            ("127.0.0.1".to_string(), 0),
            server::Bindings {
                control: control::Bindings {
                    runtime_status: Arc::new(serde_json::Map::new),
                },
                server_version: "test/0".to_string(),
                context: openai_responses_proxy_rust_relay::relay::RelayContext::from_source(
                    std::collections::HashMap::new(),
                ),
            },
            true,
        )
        .unwrap(),
    )
}

#[test]
fn connection_slots_are_bounded_and_released_on_drop() {
    let server = test_server();
    let slots: Vec<_> = (0..MAX_CONNECTIONS)
        .filter_map(|_| server.acquire_slot())
        .collect();
    assert_eq!(slots.len(), MAX_CONNECTIONS);
    assert_eq!(server.active_connections(), MAX_CONNECTIONS);
    assert!(server.acquire_slot().is_none());
    drop(slots);
    assert_eq!(server.active_connections(), 0);
    assert!(server.acquire_slot().is_some());
}

#[test]
fn server_close_wakes_accept_and_drains_active_slots() {
    let server = test_server();
    let slot = server.acquire_slot().unwrap();
    let serving = Arc::clone(&server);
    let thread = std::thread::spawn(move || serving.serve_forever());
    server.server_close();
    std::thread::sleep(Duration::from_millis(100));
    assert!(!thread.is_finished());
    let release = Instant::now();
    drop(slot);
    thread.join().unwrap();
    assert!(release.elapsed() < Duration::from_secs(2));
    assert_eq!(server.active_connections(), 0);
}

#[test]
fn refused_request_with_unread_body_closes_without_reset() {
    let server = test_server();
    let address = server.local_addr().unwrap();
    let serving = Arc::clone(&server);
    let thread = std::thread::spawn(move || serving.serve_forever());
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = "x".repeat(64 * 1024);
    let request = format!(
        "OPTIONS /healthz HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 501 "), "{response}");
    assert!(response.ends_with("501 Unsupported method\n"), "{response}");
    server.server_close();
    thread.join().unwrap();
}

#[test]
fn connections_beyond_the_limit_receive_503() {
    let server = test_server();
    let slots: Vec<_> = (0..MAX_CONNECTIONS)
        .filter_map(|_| server.acquire_slot())
        .collect();
    let address = server.local_addr().unwrap();
    let serving = Arc::clone(&server);
    let thread = std::thread::spawn(move || serving.serve_forever());
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(
        response.starts_with("HTTP/1.1 503 Service Unavailable\r\n"),
        "{response}"
    );
    assert!(response.contains("Connection: close\r\n"));
    drop(slots);
    server.server_close();
    thread.join().unwrap();
}
