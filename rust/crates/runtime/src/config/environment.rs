//! Configuration environment keys.

use super::name;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnvironmentValue {
    InstallDir,
    LogDir,
    Port,
    ProxyLog,
    WatchdogLog,
    Setting,
}

pub const ENVIRONMENT_KEYS: [(&str, &str, EnvironmentValue); 20] = [
    ("install_dir", "HOME", EnvironmentValue::InstallDir),
    ("log_dir", "STATE_HOME", EnvironmentValue::LogDir),
    ("port", "PROXY_PORT", EnvironmentValue::Port),
    ("proxy_log", "PROXY_LOG", EnvironmentValue::ProxyLog),
    (
        "watchdog_log",
        "WATCHDOG_LOG",
        EnvironmentValue::WatchdogLog,
    ),
    (
        "proxy_log_max_bytes",
        "PROXY_LOG_MAX_BYTES",
        EnvironmentValue::Setting,
    ),
    (
        "proxy_log_backup_count",
        "PROXY_LOG_BACKUP_COUNT",
        EnvironmentValue::Setting,
    ),
    (
        "watchdog_log_max_bytes",
        "WATCHDOG_LOG_MAX_BYTES",
        EnvironmentValue::Setting,
    ),
    (
        "watchdog_log_backup_count",
        "WATCHDOG_LOG_BACKUP_COUNT",
        EnvironmentValue::Setting,
    ),
    (
        "upstream_timeout",
        "UPSTREAM_TIMEOUT",
        EnvironmentValue::Setting,
    ),
    (
        "upstream_read_timeout",
        "UPSTREAM_READ_TIMEOUT",
        EnvironmentValue::Setting,
    ),
    (
        "request_body_max_bytes",
        "REQUEST_BODY_MAX_BYTES",
        EnvironmentValue::Setting,
    ),
    (
        "request_body_timeout",
        "REQUEST_BODY_TIMEOUT",
        EnvironmentValue::Setting,
    ),
    (
        "sse_buffer_max_bytes",
        "SSE_BUFFER_MAX_BYTES",
        EnvironmentValue::Setting,
    ),
    (
        "catalog_timeout",
        "CATALOG_TIMEOUT",
        EnvironmentValue::Setting,
    ),
    (
        "catalog_max_bytes",
        "CATALOG_MAX_BYTES",
        EnvironmentValue::Setting,
    ),
    (
        "watchdog_interval",
        "WATCHDOG_INTERVAL",
        EnvironmentValue::Setting,
    ),
    (
        "watchdog_max_backoff",
        "WATCHDOG_MAX_BACKOFF",
        EnvironmentValue::Setting,
    ),
    (
        "response_failed_compaction_budget",
        "RESPONSE_FAILED_COMPACTION_BUDGET",
        EnvironmentValue::Setting,
    ),
    (
        "response_failed_max_stages",
        "RESPONSE_FAILED_MAX_STAGES",
        EnvironmentValue::Setting,
    ),
];

#[must_use]
pub fn environment_key(field: &str) -> String {
    let suffix = ENVIRONMENT_KEYS
        .iter()
        .find(|(name, _, _)| *name == field)
        .map(|(_, suffix, _)| *suffix)
        .unwrap_or_else(|| panic!("unknown configuration field: {field}"));
    name(suffix)
}

#[must_use]
pub fn runtime_environment() -> Vec<String> {
    ENVIRONMENT_KEYS
        .iter()
        .map(|(_, suffix, _)| name(suffix))
        .collect()
}
