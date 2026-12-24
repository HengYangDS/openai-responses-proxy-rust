use std::io::BufReader;

use serde_json::{Value, json};

use super::handoff::protocol;
use super::handoff::transaction;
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
    assert!(error.contains("FileNotFoundError"));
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
    assert!(error.contains("'int' object has no attribute 'get'"));
}

#[test]
fn transitions_allow_only_the_protocol_graph() {
    for (from, to) in [
        ("idle", "preparing"),
        ("preparing", "ready"),
        ("ready", "committing"),
        ("committing", "serving"),
        ("serving", "finalizing"),
        ("finalizing", "finalized"),
        ("finalized", "idle"),
        ("aborting", "rolled_back"),
        ("rolled_back", "idle"),
    ] {
        assert!(transaction::validate_transition(from, to), "{from}->{to}");
    }
    assert!(!transaction::validate_transition("idle", "ready"));
    assert!(!transaction::validate_transition("finalized", "preparing"));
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
fn bounded_seconds_clamps_and_defaults_like_control() {
    assert_eq!(
        control::bounded_seconds(Some(&json!(0.0)), 0.1, 120.0, 30.0),
        0.1
    );
    assert_eq!(
        control::bounded_seconds(Some(&json!(500)), 0.1, 120.0, 30.0),
        120.0
    );
    assert_eq!(
        control::bounded_seconds(Some(&json!("2.5")), 0.1, 120.0, 30.0),
        2.5
    );
    assert_eq!(
        control::bounded_seconds(Some(&json!(true)), 0.1, 120.0, 30.0),
        30.0
    );
    assert_eq!(
        control::bounded_seconds(Some(&json!("nan")), 0.1, 120.0, 30.0),
        30.0
    );
}

#[test]
fn control_messages_round_trip_and_enforce_the_limit() {
    let mut message = protocol::JsonObject::new();
    message.insert("type".to_string(), Value::String("started".to_string()));
    message.insert("pid".to_string(), Value::from(7));
    let encoded = protocol::encode_control_message(&message, "too large").unwrap();
    assert_eq!(
        String::from_utf8(encoded).unwrap(),
        "{\"pid\":7,\"type\":\"started\"}\n"
    );
    let mut reader = BufReader::new(&b"{\"type\":\"commit\"}\n"[..]);
    let decoded = protocol::read_control_message(&mut reader).unwrap();
    assert_eq!(
        decoded.get("type"),
        Some(&Value::String("commit".to_string()))
    );
    let mut empty = BufReader::new(&b""[..]);
    assert!(protocol::read_control_message(&mut empty).is_err());
    let mut huge = protocol::JsonObject::new();
    huge.insert(
        "x".to_string(),
        Value::String("y".repeat(protocol::HANDOFF_CONTROL_MAX_BYTES)),
    );
    assert!(protocol::encode_control_message(&huge, "too large").is_err());
    assert!(protocol::listener_from_prepare(&protocol::JsonObject::new()).is_err());
}
