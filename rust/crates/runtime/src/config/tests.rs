use super::*;
use std::collections::BTreeSet;

#[test]
fn loopback_urls_use_the_listener_host() {
    assert_eq!(
        loopback_url(8792, "/responses"),
        "http://127.0.0.1:8792/responses"
    );
}

#[test]
fn load_applies_defaults_and_rejects_out_of_range_values() {
    let source = HashMap::new();
    let settings = load(&source).unwrap();
    assert_eq!(settings.port.get(), DEFAULT_PORT);
    assert_eq!(settings.proxy_log.max_bytes, DEFAULT_PROXY_LOG_MAX_BYTES);
    assert_eq!(settings.request_body_max_bytes, 16 * 1024 * 1024);

    let mut invalid = HashMap::new();
    invalid.insert(environment_key("port"), "70000".to_string());
    assert_eq!(
        load(&invalid).unwrap_err(),
        "OPENAI_RESPONSES_PROXY_RUST_PROXY_PORT must be an integer in 1..65535"
    );
}

#[test]
fn environment_names_share_the_product_prefix() {
    assert_eq!(name("HOME"), format!("{ENVIRONMENT_PREFIX}_HOME"));
    assert_eq!(runtime_environment().len(), 20);
    assert_eq!(
        runtime_environment(),
        [
            "HOME",
            "STATE_HOME",
            "PROXY_PORT",
            "PROXY_LOG",
            "WATCHDOG_LOG",
            "PROXY_LOG_MAX_BYTES",
            "PROXY_LOG_BACKUP_COUNT",
            "WATCHDOG_LOG_MAX_BYTES",
            "WATCHDOG_LOG_BACKUP_COUNT",
            "UPSTREAM_TIMEOUT",
            "UPSTREAM_READ_TIMEOUT",
            "REQUEST_BODY_MAX_BYTES",
            "REQUEST_BODY_TIMEOUT",
            "SSE_BUFFER_MAX_BYTES",
            "CATALOG_TIMEOUT",
            "CATALOG_MAX_BYTES",
            "WATCHDOG_INTERVAL",
            "WATCHDOG_MAX_BACKOFF",
            "RESPONSE_FAILED_COMPACTION_BUDGET",
            "RESPONSE_FAILED_MAX_STAGES",
        ]
        .map(name)
    );
    assert_eq!(environment_key("port"), name("PROXY_PORT"));
}

#[test]
#[should_panic(expected = "unknown configuration field: missing")]
fn environment_key_rejects_unknown_fields() {
    let _ = environment_key("missing");
}

#[test]
fn configuration_reference_lists_every_environment_key() {
    let reference = include_str!("../../../../../docs/reference/configuration.md");
    let prefix = format!("{ENVIRONMENT_PREFIX}_");
    let mut documented = BTreeSet::new();
    for token in
        reference.split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
    {
        if token.starts_with(&prefix) && token.len() > prefix.len() {
            documented.insert(token.to_string());
        }
    }
    let declared: BTreeSet<String> = runtime_environment().into_iter().collect();
    assert_eq!(documented, declared);
}

#[test]
fn load_carries_timeouts_as_seconds_and_refuses_invalid_values() {
    let mut source = HashMap::new();
    source.insert(environment_key("upstream_timeout"), "30".to_string());
    source.insert(environment_key("request_body_timeout"), "0.001".to_string());
    let settings = load(&source).unwrap();
    assert_eq!(settings.upstream_timeout.get(), 30.0);
    assert_eq!(settings.request_body_timeout.get(), 0.001);

    for port in ["0", "65536"] {
        let mut invalid = HashMap::new();
        invalid.insert(environment_key("port"), port.to_string());
        assert_eq!(
            load(&invalid).unwrap_err(),
            format!(
                "{} must be an integer in 1..{MAX_TCP_PORT}",
                environment_key("port")
            )
        );
    }
    let mut invalid = HashMap::new();
    invalid.insert(environment_key("upstream_timeout"), "-1".to_string());
    assert_eq!(
        load(&invalid).unwrap_err(),
        format!(
            "{} must be a finite number in 0.001..3600",
            environment_key("upstream_timeout")
        )
    );
}
