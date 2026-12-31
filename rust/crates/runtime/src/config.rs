//! Listener configuration.

use crate::errors;
use std::collections::HashMap;

use super::identity::{ENVIRONMENT_PREFIX, PRODUCT_SLUG};

pub const MAX_TCP_PORT: i64 = 65535;
pub const DEFAULT_PORT: i64 = 8792;
pub const DEFAULT_PROXY_LOG_MAX_BYTES: i64 = 4 * 1024 * 1024;
pub const DEFAULT_PROXY_LOG_BACKUP_COUNT: i64 = 3;
pub const DEFAULT_WATCHDOG_LOG_MAX_BYTES: i64 = 512 * 1024;
pub const DEFAULT_WATCHDOG_LOG_BACKUP_COUNT: i64 = 2;
pub const DEFAULT_UPSTREAM_TIMEOUT: f64 = 900.0;
pub const DEFAULT_UPSTREAM_READ_TIMEOUT: f64 = 240.0;
pub const DEFAULT_REQUEST_BODY_MAX_BYTES: i64 = 16 * 1024 * 1024;
pub const DEFAULT_REQUEST_BODY_TIMEOUT: f64 = 30.0;
pub const DEFAULT_SSE_BUFFER_MAX_BYTES: i64 = 64 * 1024 * 1024;
pub const DEFAULT_CATALOG_TIMEOUT: f64 = 30.0;
pub const DEFAULT_CATALOG_MAX_BYTES: i64 = 8 * 1024 * 1024;
pub const DEFAULT_WATCHDOG_INTERVAL: f64 = 15.0;
pub const DEFAULT_WATCHDOG_MAX_BACKOFF: f64 = 120.0;
pub const DEFAULT_RESPONSE_FAILED_COMPACTION_BUDGET: i64 = 512 * 1024;
pub const DEFAULT_RESPONSE_FAILED_MAX_STAGES: i64 = 3;

pub fn name(suffix: &str) -> String {
    format!("{ENVIRONMENT_PREFIX}_{suffix}")
}

pub const ENVIRONMENT_KEYS: [(&str, &str); 20] = [
    ("install_dir", "HOME"),
    ("log_dir", "STATE_HOME"),
    ("port", "PROXY_PORT"),
    ("proxy_log", "PROXY_LOG"),
    ("watchdog_log", "WATCHDOG_LOG"),
    ("proxy_log_max_bytes", "PROXY_LOG_MAX_BYTES"),
    ("proxy_log_backup_count", "PROXY_LOG_BACKUP_COUNT"),
    ("watchdog_log_max_bytes", "WATCHDOG_LOG_MAX_BYTES"),
    ("watchdog_log_backup_count", "WATCHDOG_LOG_BACKUP_COUNT"),
    ("upstream_timeout", "UPSTREAM_TIMEOUT"),
    ("upstream_read_timeout", "UPSTREAM_READ_TIMEOUT"),
    ("request_body_max_bytes", "REQUEST_BODY_MAX_BYTES"),
    ("request_body_timeout", "REQUEST_BODY_TIMEOUT"),
    ("sse_buffer_max_bytes", "SSE_BUFFER_MAX_BYTES"),
    ("catalog_timeout", "CATALOG_TIMEOUT"),
    ("catalog_max_bytes", "CATALOG_MAX_BYTES"),
    ("watchdog_interval", "WATCHDOG_INTERVAL"),
    ("watchdog_max_backoff", "WATCHDOG_MAX_BACKOFF"),
    (
        "response_failed_compaction_budget",
        "RESPONSE_FAILED_COMPACTION_BUDGET",
    ),
    ("response_failed_max_stages", "RESPONSE_FAILED_MAX_STAGES"),
];

pub fn environment_key(field: &str) -> String {
    let suffix = ENVIRONMENT_KEYS
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, suffix)| *suffix)
        .unwrap_or_else(|| panic!("unknown configuration field: {field}"));
    name(suffix)
}

pub fn runtime_environment() -> Vec<String> {
    ENVIRONMENT_KEYS
        .iter()
        .map(|(_, suffix)| name(suffix))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogRetention {
    pub path: String,
    pub max_bytes: i64,
    pub backup_count: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub host: String,
    pub port: i64,
    pub proxy_log: LogRetention,
    pub watchdog_log: LogRetention,
    pub upstream_timeout: f64,
    pub upstream_read_timeout: f64,
    pub request_body_max_bytes: i64,
    pub request_body_timeout: f64,
    pub sse_buffer_max_bytes: i64,
    pub catalog_timeout: f64,
    pub catalog_max_bytes: i64,
    pub watchdog_interval: f64,
    pub watchdog_max_backoff: f64,
    pub response_failed_compaction_budget: i64,
    pub response_failed_max_stages: i64,
}

impl Settings {
    pub fn listener(&self) -> (String, i64) {
        (self.host.clone(), self.port)
    }
}

pub fn listener_host() -> &'static str {
    "127.0.0.1"
}

pub fn loopback_url(port: i64, path: &str) -> String {
    format!("http://{}:{port}{path}", listener_host())
}

pub fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/".to_string())
}

fn absolute_lexical(raw: &str) -> String {
    let joined = if raw.starts_with('/') {
        raw.to_string()
    } else {
        let cwd = std::env::current_dir()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".to_string());
        if raw.is_empty() {
            cwd
        } else {
            format!("{cwd}/{raw}")
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

pub fn posix_join(left: &str, right: &str) -> String {
    if right.starts_with('/') || left.is_empty() {
        right.to_string()
    } else if left.ends_with('/') {
        format!("{left}{right}")
    } else {
        format!("{left}/{right}")
    }
}

fn absolute_override(source: &HashMap<String, String>, key: &str) -> Option<String> {
    let raw = source.get(key).map(String::as_str).unwrap_or("");
    if raw.is_empty() {
        return None;
    }
    let expanded = if raw == "~" || raw.starts_with("~/") {
        let home = source
            .get("HOME")
            .filter(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(home_dir);
        if raw.len() > 1 {
            posix_join(&home, &raw[2..])
        } else {
            home
        }
    } else {
        raw.to_string()
    };
    if expanded.starts_with('/') {
        Some(expanded)
    } else {
        Some(absolute_lexical(&expanded))
    }
}

fn absolute_path(source: &HashMap<String, String>, key: &str) -> Option<String> {
    let raw = source.get(key).map(String::as_str).unwrap_or("");
    if !raw.is_empty() && raw.starts_with('/') {
        Some(raw.to_string())
    } else {
        None
    }
}

pub fn default_data_dir(source: Option<&HashMap<String, String>>) -> String {
    let home = home_dir();
    if cfg!(target_os = "macos") {
        return posix_join(
            &posix_join(&home, "Library/Application Support"),
            PRODUCT_SLUG,
        );
    }
    let base = source
        .and_then(|map| absolute_path(map, "XDG_DATA_HOME"))
        .unwrap_or_else(|| posix_join(&home, ".local/share"));
    posix_join(&base, PRODUCT_SLUG)
}

pub fn data_dir(source: &HashMap<String, String>) -> String {
    if let Some(override_path) = absolute_override(source, &environment_key("install_dir")) {
        return override_path;
    }
    default_data_dir(Some(source))
}

pub fn state_dir(source: &HashMap<String, String>) -> String {
    if let Some(override_path) = absolute_override(source, &environment_key("log_dir")) {
        return override_path;
    }
    let home = home_dir();
    if cfg!(target_os = "macos") {
        return posix_join(&posix_join(&home, "Library/Logs"), PRODUCT_SLUG);
    }
    let base = absolute_path(source, "XDG_STATE_HOME")
        .unwrap_or_else(|| posix_join(&home, ".local/state"));
    posix_join(&base, PRODUCT_SLUG)
}

fn parse_decimal_int(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (sign, digits) = match trimmed.as_bytes()[0] {
        b'-' => (-1i64, &trimmed[1..]),
        b'+' => (1i64, &trimmed[1..]),
        _ => (1i64, trimmed),
    };
    let cleaned: String = digits.chars().filter(|c| *c != '_').collect();
    if cleaned.is_empty() || !cleaned.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    cleaned
        .parse::<i64>()
        .ok()
        .and_then(|value| value.checked_mul(sign))
}

fn integer(
    source: &HashMap<String, String>,
    key: &str,
    default: i64,
    minimum: i64,
    maximum: i64,
) -> errors::Result<i64> {
    let raw = source
        .get(key)
        .cloned()
        .unwrap_or_else(|| default.to_string());
    let value = parse_decimal_int(&raw).ok_or_else(|| {
        errors::plain(format!("{key} must be an integer in {minimum}..{maximum}"))
    })?;
    if !(minimum..=maximum).contains(&value) {
        return Err(errors::plain(format!(
            "{key} must be an integer in {minimum}..{maximum}"
        )));
    }
    Ok(value)
}

fn fmt_general(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let formatted = format!("{value}");
        formatted
    }
}

fn number(
    source: &HashMap<String, String>,
    key: &str,
    default: f64,
    minimum: f64,
    maximum: f64,
) -> errors::Result<f64> {
    let raw = source
        .get(key)
        .cloned()
        .unwrap_or_else(|| default.to_string());
    let trimmed = raw.trim();
    let value = trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= minimum && *v <= maximum);
    let Some(value) = value else {
        return Err(errors::plain(format!(
            "{key} must be a finite number in {}..{}",
            fmt_general(minimum),
            fmt_general(maximum)
        )));
    };
    Ok(value)
}

pub fn listener_port(source: &HashMap<String, String>) -> errors::Result<i64> {
    integer(source, &environment_key("port"), DEFAULT_PORT, 1, 65535)
}

pub fn proxy_log_path(source: &HashMap<String, String>) -> String {
    absolute_path(source, &environment_key("proxy_log"))
        .unwrap_or_else(|| posix_join(&state_dir(source), "proxy.log"))
}

pub fn watchdog_log_path(source: &HashMap<String, String>) -> String {
    absolute_path(source, &environment_key("watchdog_log"))
        .unwrap_or_else(|| posix_join(&state_dir(source), "watchdog.log"))
}

pub fn load(source: &HashMap<String, String>) -> errors::Result<Settings> {
    Ok(Settings {
        host: listener_host().to_string(),
        port: listener_port(source)?,
        proxy_log: LogRetention {
            path: proxy_log_path(source),
            max_bytes: integer(
                source,
                &environment_key("proxy_log_max_bytes"),
                DEFAULT_PROXY_LOG_MAX_BYTES,
                4 * 1024,
                64 * 1024 * 1024,
            )?,
            backup_count: integer(
                source,
                &environment_key("proxy_log_backup_count"),
                DEFAULT_PROXY_LOG_BACKUP_COUNT,
                0,
                10,
            )?,
        },
        watchdog_log: LogRetention {
            path: watchdog_log_path(source),
            max_bytes: integer(
                source,
                &environment_key("watchdog_log_max_bytes"),
                DEFAULT_WATCHDOG_LOG_MAX_BYTES,
                4 * 1024,
                64 * 1024 * 1024,
            )?,
            backup_count: integer(
                source,
                &environment_key("watchdog_log_backup_count"),
                DEFAULT_WATCHDOG_LOG_BACKUP_COUNT,
                0,
                10,
            )?,
        },
        upstream_timeout: number(
            source,
            &environment_key("upstream_timeout"),
            DEFAULT_UPSTREAM_TIMEOUT,
            0.001,
            3600.0,
        )?,
        upstream_read_timeout: number(
            source,
            &environment_key("upstream_read_timeout"),
            DEFAULT_UPSTREAM_READ_TIMEOUT,
            0.001,
            3600.0,
        )?,
        request_body_max_bytes: integer(
            source,
            &environment_key("request_body_max_bytes"),
            DEFAULT_REQUEST_BODY_MAX_BYTES,
            4096,
            256 * 1024 * 1024,
        )?,
        request_body_timeout: number(
            source,
            &environment_key("request_body_timeout"),
            DEFAULT_REQUEST_BODY_TIMEOUT,
            0.001,
            300.0,
        )?,
        sse_buffer_max_bytes: integer(
            source,
            &environment_key("sse_buffer_max_bytes"),
            DEFAULT_SSE_BUFFER_MAX_BYTES,
            4096,
            256 * 1024 * 1024,
        )?,
        catalog_timeout: number(
            source,
            &environment_key("catalog_timeout"),
            DEFAULT_CATALOG_TIMEOUT,
            0.001,
            300.0,
        )?,
        catalog_max_bytes: integer(
            source,
            &environment_key("catalog_max_bytes"),
            DEFAULT_CATALOG_MAX_BYTES,
            4096,
            64 * 1024 * 1024,
        )?,
        watchdog_interval: number(
            source,
            &environment_key("watchdog_interval"),
            DEFAULT_WATCHDOG_INTERVAL,
            0.1,
            3600.0,
        )?,
        watchdog_max_backoff: number(
            source,
            &environment_key("watchdog_max_backoff"),
            DEFAULT_WATCHDOG_MAX_BACKOFF,
            0.1,
            86400.0,
        )?,
        response_failed_compaction_budget: integer(
            source,
            &environment_key("response_failed_compaction_budget"),
            DEFAULT_RESPONSE_FAILED_COMPACTION_BUDGET,
            4 * 1024,
            64 * 1024 * 1024,
        )?,
        response_failed_max_stages: integer(
            source,
            &environment_key("response_failed_max_stages"),
            DEFAULT_RESPONSE_FAILED_MAX_STAGES,
            0,
            8,
        )?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(settings.port, DEFAULT_PORT);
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
        let declared: Vec<String> = ENVIRONMENT_KEYS
            .iter()
            .map(|(field, _)| environment_key(field))
            .collect();
        assert_eq!(declared, runtime_environment());
    }
}
