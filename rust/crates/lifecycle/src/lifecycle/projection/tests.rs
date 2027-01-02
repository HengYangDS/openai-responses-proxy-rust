use super::*;

#[test]
fn manifest_bytes_matches_pretty_json() {
    let value = json!({"unicode": "é", "nested": {"z": 1, "a": 2}});
    let bytes = manifest_bytes(&value).unwrap();
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "{\n  \"nested\": {\n    \"a\": 2,\n    \"z\": 1\n  },\n  \"unicode\": \"\\u00e9\"\n}\n"
    );
}

#[test]
fn serving_payload_sha_converts_digest_errors() {
    let error = manifest_serving_payload_sha256(&json!({})).unwrap_err();
    assert_eq!(
        error,
        "InstallError: serving payload files do not match the declared inventory"
    );
}
