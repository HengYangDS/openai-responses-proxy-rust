use serde_json::json;

use super::{addressing, encoded, upstream};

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
    let _settings_guard = super::settings::CONFIGURE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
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
