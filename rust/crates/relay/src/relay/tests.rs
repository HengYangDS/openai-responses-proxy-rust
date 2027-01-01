use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;

use openai_responses_proxy_rust_runtime::errors;
use serde_json::json;

use super::transport::DownstreamTransport;
use super::{addressing, clock, encoded, sse, upstream};

#[test]
fn resolve_accepts_loopback_http_and_remote_https() {
    let local = addressing::resolve("/http/localhost/v1/responses").expect("local target");
    assert_eq!(local.origin, "http://localhost/v1");
    assert_eq!(local.url, "http://localhost/v1/responses");
    assert_eq!(local.resource, "responses");

    let remote =
        addressing::resolve("/https/example.com/v1/models?limit=2").expect("remote target");
    assert_eq!(remote.origin, "https://example.com/v1");
    assert_eq!(remote.url, "https://example.com/v1/models?limit=2");
    assert_eq!(remote.resource, "models");
}

#[test]
fn resolve_rejects_non_route_shapes() {
    assert!(addressing::resolve("/http/example.com/v1/responses").is_none());
    assert!(addressing::resolve("/https/example.com/v1/../responses").is_none());
    assert!(addressing::resolve("/https/example.com/v1/responses#frag").is_none());
    assert!(addressing::resolve("https://example.com/v1/responses").is_none());
    assert!(addressing::resolve("/ftp/example.com/v1/responses").is_none());
}

#[test]
fn header_value_folds_names_and_keeps_value_type() {
    let headers = json!({
        "Content-Type": "text/plain",
        "X-Data": {"$bytes": [1, 2, 3]},
    });
    assert_eq!(
        upstream::header_value(&headers, "content-type", "").unwrap(),
        json!("text/plain")
    );
    assert_eq!(
        upstream::header_value(&headers, "x-data", "").unwrap(),
        json!({"$bytes": [1, 2, 3]})
    );
    assert_eq!(
        upstream::header_value(&headers, "missing", "fallback").unwrap(),
        json!("fallback")
    );
}

#[test]
fn encoded_conversions_follow_markers() {
    assert_eq!(
        encoded::as_int(&json!({"$int": "9223372036854775807"})),
        Some(9223372036854775807)
    );
    assert_eq!(encoded::as_int(&json!("12")), None);
    assert_eq!(
        encoded::as_float(&json!({"$num": "Infinity"})),
        Some(f64::INFINITY)
    );
    assert!(!encoded::truthy(&json!({"$undefined": true})));
    assert_eq!(encoded::strip_space("\u{3000} x \u{00a0}"), "x");
    assert!(
        encoded::dict_items(&json!("ab"))
            .unwrap_err()
            .to_string()
            .contains("has no attribute 'items'")
    );
}

#[test]
fn provider_bound_degradation_swaps_in_the_sanitized_body() {
    use super::exchange::{apply_provider_bound_degradation, prepare_provider_bound_degradation};
    use super::exchange_state::{ExchangeRequest, build_exchange};

    let target = addressing::resolve("/http/localhost/v1/responses").expect("local target");
    let body = br#"{"store":false,"input":[{"type":"agent_message","author":"a","recipient":"b","content":"hello","encrypted_content":"abc"}]}"#.to_vec();
    let handler = json!({"$object": "Handler", "attrs": {"path": "/http/localhost/v1/responses"}});
    let headers = json!({});
    let mut exchange = build_exchange(ExchangeRequest {
        handler: &handler,
        method: "POST",
        request_id: 7,
        body: body.clone(),
        target: &target,
        headers: &headers,
        input_dependencies: json!(null),
        prompt_cache_key_removed: false,
    });
    assert!(prepare_provider_bound_degradation(&mut exchange).unwrap());
    assert!(apply_provider_bound_degradation(&mut exchange).unwrap());
    assert!(exchange.used_provider_bound_degradation);
    assert!(exchange.provider_bound_body.is_none());
    let text = String::from_utf8(exchange.attempt_body.clone()).unwrap();
    assert!(text.contains("opaque provider content omitted"));
    assert_ne!(exchange.attempt_body, body);
    assert!(!prepare_provider_bound_degradation(&mut exchange).unwrap());
}

struct ScriptedUpstream {
    port: u16,
    thread: JoinHandle<()>,
}

impl ScriptedUpstream {
    fn start(content_type: &str, body: &[u8]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind scripted upstream");
        let port = listener.local_addr().unwrap().port();
        let head =
            format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n");
        let script: Vec<u8> = head.bytes().chain(body.iter().copied()).collect();
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept scripted upstream");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            read_request(&mut stream);
            for byte in script {
                if stream.write_all(&[byte]).is_err() {
                    return;
                }
                let _ = stream.flush();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self { port, thread }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/v1/responses", self.port)
    }

    fn join(self) {
        self.thread.join().unwrap();
    }
}

fn read_request(stream: &mut TcpStream) {
    let mut buffer = Vec::new();
    let mut byte = [0u8; 1];
    while !buffer.ends_with(b"\r\n\r\n") {
        if stream.read_exact(&mut byte).is_err() {
            return;
        }
        buffer.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&buffer);
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
}

struct RecordingTransport {
    written: Mutex<Vec<u8>>,
}

impl RecordingTransport {
    fn new() -> Self {
        Self {
            written: Mutex::new(Vec::new()),
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.written.lock().unwrap()).into_owned()
    }
}

impl DownstreamTransport for RecordingTransport {
    fn send_response(&self, _status: i64, _response_only: bool) -> errors::Result<()> {
        Ok(())
    }
    fn send_header(&self, _name: &str, _value: &str) -> errors::Result<()> {
        Ok(())
    }
    fn end_headers(&self) -> errors::Result<()> {
        Ok(())
    }
    fn write(&self, data: &[u8]) -> errors::Result<()> {
        self.written.lock().unwrap().extend_from_slice(data);
        Ok(())
    }
    fn flush(&self) -> errors::Result<()> {
        Ok(())
    }
    fn set_close(&self) {}
    fn date_time_string(&self) -> String {
        "Thu, 01 Jan 1970 00:00:00 GMT".to_string()
    }
    fn get_timeout(&self) -> errors::Result<Option<f64>> {
        Ok(None)
    }
    fn set_timeout(&self, _timeout: Option<f64>) -> errors::Result<()> {
        Ok(())
    }
    fn read_request_body(&self, _length: usize, _timeout: f64) -> errors::Result<Vec<u8>> {
        Ok(Vec::new())
    }
    fn header_values(&self, _name: &str) -> Vec<String> {
        Vec::new()
    }
}

#[test]
fn scripted_clock_overrides_and_restores_monotonic_time() {
    let before = clock::monotonic();
    {
        let frozen = clock::freeze(1000.0);
        assert_eq!(clock::monotonic(), 1000.0);
        frozen.advance(2.5);
        assert_eq!(clock::monotonic(), 1002.5);
    }
    assert!(clock::monotonic() >= before);
}

#[test]
fn sse_relay_reassembles_a_byte_at_a_time_upstream_stream() {
    let body = concat!(
        "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"status\":\"in_progress\"}}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"status\":\"completed\",\"output\":[]}}\n\n",
    );
    let upstream = ScriptedUpstream::start("text/event-stream", body.as_bytes());
    let response =
        upstream::open_request(&upstream.url(), "POST", &json!({}), b"{}", 5.0).expect("open");
    let transport = RecordingTransport::new();
    let deadline = clock::monotonic() + 30.0;
    let result = sse::read_one_stream(
        &transport,
        &response,
        &mut |_, _| Ok(()),
        Some(deadline),
        false,
    )
    .expect("relay SSE");
    upstream::close_quietly(&response);
    upstream.join();
    assert_eq!(result.terminal.as_deref(), Some("response.completed"));
    assert_eq!(result.events, 2);
    assert!(result.wrote_downstream);
    assert!(result.error.is_none(), "{:?}", result.error);
    let relayed = transport.text();
    assert_eq!(relayed.matches("data: ").count(), 2, "{relayed}");
    assert!(relayed.contains("response.created"), "{relayed}");
    assert!(relayed.contains("response.completed"), "{relayed}");
}

#[test]
fn read_body_reassembles_a_byte_at_a_time_upstream_body() {
    let body = br#"{"id":"resp_1","status":"completed","output":[]}"#;
    let upstream = ScriptedUpstream::start("application/json", body);
    let response =
        upstream::open_request(&upstream.url(), "POST", &json!({}), b"{}", 5.0).expect("open");
    let deadline = clock::monotonic() + 30.0;
    let read = upstream::read_body(&response, deadline, 4096).expect("read body");
    upstream::close_quietly(&response);
    upstream.join();
    assert_eq!(read, body);
}

#[test]
fn read_chunk_reports_the_exchange_deadline_after_the_frozen_clock_advances() {
    let upstream = ScriptedUpstream::start("text/event-stream", b"data: ");
    let _frozen = clock::freeze(1000.0);
    let response =
        upstream::open_request(&upstream.url(), "POST", &json!({}), b"{}", 5.0).expect("open");
    let deadline = 1010.0;
    let first = upstream::read_chunk(&response, deadline, 8192, None).expect("first chunk");
    assert!(!first.is_empty());
    _frozen.advance(20.0);
    let error = upstream::read_chunk(&response, deadline, 8192, None).expect_err("expired");
    assert!(error.is_class(upstream::EXCHANGE_DEADLINE), "{error}");
    upstream::close_quietly(&response);
    upstream.join();
}

#[test]
fn read_chunk_reports_the_deadline_when_the_body_arrives_after_it_passes() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind slow upstream");
    let port = listener.local_addr().unwrap().port();
    let upstream = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept slow upstream");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        stream.flush().unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let _ = stream.write_all(b"data: x\n\n");
        let _ = stream.flush();
    });
    let frozen = clock::freeze(1000.0);
    let response = upstream::open_request(
        &format!("http://127.0.0.1:{port}/v1/responses"),
        "POST",
        &json!({}),
        b"{}",
        5.0,
    )
    .expect("open");
    let advancer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        frozen.advance(20.0);
        std::thread::sleep(Duration::from_millis(500));
    });
    let error = upstream::read_chunk(&response, 1010.0, 8192, None)
        .expect_err("deadline passed during the body read");
    assert!(error.is_class(upstream::EXCHANGE_DEADLINE), "{error}");
    advancer.join().unwrap();
    upstream::close_quietly(&response);
    upstream.join().unwrap();
}
