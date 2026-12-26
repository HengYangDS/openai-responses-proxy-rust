use serde_json::{Value, json};

use super::{addressing, clock, encoded, upstream, upstream_idna};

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

fn find_handler<'a>(opener: &'a Value, name: &str) -> &'a Value {
    opener["attrs"]["handlers"]
        .as_array()
        .expect("handlers array")
        .iter()
        .find(|handler| handler["$object"] == name)
        .expect("handler present")
}

#[test]
fn deadline_opener_keeps_deadline_and_defaults_context() {
    let opener = upstream::deadline_opener(&json!(12345), &Value::Null);
    let https = find_handler(&opener, "_DeadlineHTTPSHandler");
    assert_eq!(https["attrs"]["_deadline"], json!(12345));
    assert_eq!(https["attrs"]["_context"]["$object"], json!("SSLContext"));
    assert_eq!(https["attrs"]["_tls_context"], Value::Null);
    let http = find_handler(&opener, "_DeadlineHTTPHandler");
    assert_eq!(http["attrs"]["_deadline"], json!(12345));
}

#[test]
fn deadline_opener_uses_supplied_context() {
    let context = json!({"$object": "SSLContext", "attrs": {"verify_mode": 0}});
    let opener = upstream::deadline_opener(&json!(7), &context);
    let https = find_handler(&opener, "_DeadlineHTTPSHandler");
    assert_eq!(https["attrs"]["_context"], context);
    assert_eq!(https["attrs"]["_tls_context"], context);
}

#[test]
fn remaining_until_rejects_expired_deadline() {
    let error = upstream::remaining_until(-1.0).expect_err("expired deadline");
    assert!(error.is_class(upstream::EXCHANGE_DEADLINE));
    let remaining = upstream::remaining_until(clock::monotonic() + 30.0).expect("future deadline");
    assert!(remaining > 0.0 && remaining <= 30.0);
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
fn idna_check_reports_empty_and_long_labels() {
    assert!(upstream_idna::idna_check("example.com").is_ok());
    let empty = upstream_idna::idna_check("a..b").expect_err("empty label");
    assert!(empty.to_string().contains("label empty"));
    let long = format!("{}.com", "a".repeat(64));
    let too_long = upstream_idna::idna_check(&long).expect_err("long label");
    assert!(too_long.to_string().contains("label too long"));
}
