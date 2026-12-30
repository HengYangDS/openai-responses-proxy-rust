use std::io::BufReader;

use serde_json::{Value, json};

use super::transport::{LineRead, read_line_bounded};
use super::{digest, identity, inventory};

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
