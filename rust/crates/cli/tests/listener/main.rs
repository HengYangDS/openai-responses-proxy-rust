mod support;

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use support::*;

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
    assert_eq!(
        catalog.status,
        200,
        "{}",
        String::from_utf8_lossy(&catalog.body)
    );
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

#[test]
fn provider_bound_degradation_records_accepted_recovery() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-rust-degradation-test-{}",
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
    let body = br#"{"model":"gpt-5","store":false,"input":[{"type":"agent_message","author":"a","recipient":"b","content":"hello","encrypted_content":"abc"}]}"#;
    let response = parse_response(&request_raw(
        port,
        "POST",
        &format!("/http/{authority}/v1/responses"),
        &[("Content-Type", "application/json")],
        body,
    ));
    let health = request(port, "/healthz");
    let streamed = parse_response(&request_raw(
        port,
        "POST",
        &format!("/http/{authority}/v1/responses"),
        &[("Content-Type", "application/json"), ("X-Test-Stream", "1")],
        body,
    ));
    let health_after_stream = request(port, "/healthz");
    stop_upstream.store(true, Ordering::SeqCst);
    let seen = upstream_thread.join().unwrap();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(
        response.status,
        200,
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    assert_eq!(
        streamed.status,
        200,
        "{}",
        String::from_utf8_lossy(&streamed.body)
    );
    assert!(
        String::from_utf8_lossy(&streamed.body).contains("response.completed"),
        "{}",
        String::from_utf8_lossy(&streamed.body)
    );
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen[0].contains("encrypted_content"), "{seen:?}");
    assert!(!seen[1].contains("\"encrypted_content\""), "{seen:?}");
    assert!(
        seen[1].contains("opaque provider content omitted"),
        "{seen:?}"
    );
    assert!(seen[2].contains("encrypted_content"), "{seen:?}");
    assert!(!seen[3].contains("\"encrypted_content\""), "{seen:?}");
    let counters = |raw: &str| -> Value {
        serde_json::from_str::<Value>(raw.split_once("\r\n\r\n").unwrap().1).unwrap()["counters"]
            .clone()
    };
    let after_json = counters(&health);
    assert_eq!(after_json["provider_bound_content_recovery_attempts"], 1);
    assert_eq!(after_json["provider_bound_content_recovery_accepted"], 1);
    let after_stream = counters(&health_after_stream);
    assert_eq!(after_stream["provider_bound_content_recovery_attempts"], 2);
    assert_eq!(after_stream["provider_bound_content_recovery_accepted"], 2);
}

#[test]
fn json_incomplete_response_is_not_counted_completed() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-rust-incomplete-test-{}",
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
    let response = parse_response(&request_raw(
        port,
        "POST",
        &format!("/http/{authority}/v1/responses"),
        &[
            ("Content-Type", "application/json"),
            ("X-Test-Incomplete", "1"),
        ],
        br#"{"model":"gpt-5","input":"hi"}"#,
    ));
    let health = request(port, "/healthz");
    stop_upstream.store(true, Ordering::SeqCst);
    let _ = upstream_thread.join().unwrap();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(
        response.status,
        200,
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    assert!(String::from_utf8_lossy(&response.body).contains("\"status\":\"incomplete\""));
    let payload: Value = serde_json::from_str(health.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(payload["counters"]["responses_received"], 1);
    assert_eq!(payload["counters"]["responses_completed"], 0);
    assert_eq!(
        payload["last_failure"]["classification"],
        "response_incomplete"
    );
}

#[test]
fn second_response_failed_stage_uses_remapped_dependencies() {
    let base = std::env::temp_dir().join(format!(
        "openai-responses-proxy-rust-response-failed-test-{}",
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
    let old = "x".repeat(120);
    let body = format!(
        r#"{{"model":"m","store":false,"input":[{{"type":"message","role":"user","content":"{old}"}},{{"type":"message","role":"assistant","content":"{old} answer"}},{{"type":"agent_message","author":"a","recipient":"b","content":"note"}},{{"type":"message","role":"user","content":"new"}}]}}"#
    );
    let response = parse_response(&request_raw(
        port,
        "POST",
        &format!("/http/{authority}/v1/responses"),
        &[
            ("Content-Type", "application/json"),
            ("X-Test-Response-Failed", "1"),
        ],
        body.as_bytes(),
    ));
    let health = request(port, "/healthz");
    stop_upstream.store(true, Ordering::SeqCst);
    let seen = upstream_thread.join().unwrap();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(
        response.status,
        503,
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    assert!(
        String::from_utf8_lossy(&response.body).contains("response_failed_recovery_exhausted"),
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[0].contains("answer"), "{seen:?}");
    assert!(!seen[1].contains("answer"), "{seen:?}");
    assert!(seen[1].contains("new"), "{seen:?}");
    let counters = serde_json::from_str::<Value>(health.split_once("\r\n\r\n").unwrap().1).unwrap()
        ["counters"]
        .clone();
    assert_eq!(counters["response_failed_compaction_attempts"], 1);
    assert_eq!(counters["response_failed_recovery_exhausted"], 1);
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
    let missing = request(port, "/unknown-route");
    let handoff = String::from_utf8_lossy(&request_raw(
        port,
        "POST",
        "/control/handoff",
        &[("Content-Type", "application/json")],
        b"{}",
    ))
    .into_owned();
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
    assert!(raw.starts_with("HTTP/1.1 200 OK\r\n"), "{raw}");
    assert!(raw.contains("\"accepting\":true"), "{raw}");
    assert!(!raw.contains("handoff_"), "{raw}");
    assert!(!raw.contains("active_handlers"), "{raw}");
    assert!(
        handoff.starts_with("HTTP/1.1 404 Not Found\r\n"),
        "{handoff}"
    );
    assert!(handoff.contains("upstream_route_invalid"), "{handoff}");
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
