//! Process-local relay settings, loaded from the validated runtime configuration.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use openai_responses_proxy_rust_runtime::config::{self, Settings};

/// Relay policy that is not part of the runtime configuration.
pub const LARGE_REQUEST_BYTES: usize = 400_000;
pub const LOCAL_CLIENT_REFUSAL_LOG_SECONDS: f64 = 60.0;

static SETTINGS: LazyLock<Mutex<Settings>> = LazyLock::new(|| Mutex::new(defaults()));

fn defaults() -> Settings {
    config::load(&HashMap::new()).expect("built-in runtime defaults are valid")
}

/// Apply the runtime configuration; an invalid source keeps the defaults.
pub fn configure(source: HashMap<String, String>) {
    if let Ok(settings) = config::load(&source)
        && let Ok(mut current) = SETTINGS.lock()
    {
        *current = settings;
    }
}

fn current() -> Settings {
    SETTINGS
        .lock()
        .map(|settings| settings.clone())
        .unwrap_or_else(|_| defaults())
}

pub fn upstream_timeout() -> f64 {
    current().upstream_timeout
}

pub fn upstream_read_timeout() -> f64 {
    current().upstream_read_timeout
}

pub fn request_body_max_bytes() -> i64 {
    current().request_body_max_bytes
}

pub fn request_body_timeout() -> f64 {
    current().request_body_timeout
}

pub fn sse_buffer_max_bytes() -> i64 {
    current().sse_buffer_max_bytes
}

pub fn catalog_timeout() -> f64 {
    current().catalog_timeout
}

pub fn catalog_max_bytes() -> i64 {
    current().catalog_max_bytes
}

pub fn response_failed_compaction_budget() -> i64 {
    current().response_failed_compaction_budget
}

pub fn response_failed_max_stages() -> i64 {
    current().response_failed_max_stages
}

pub fn proxy_log_path() -> PathBuf {
    PathBuf::from(current().proxy_log.path)
}

pub fn proxy_log_max_bytes() -> i64 {
    current().proxy_log.max_bytes
}

pub fn proxy_log_backup_count() -> i64 {
    current().proxy_log.backup_count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configure_applies_runtime_settings() {
        let mut source = HashMap::new();
        source.insert(config::proxy_log_backup_count_env(), "7".to_string());
        source.insert(config::upstream_timeout_env(), "12.5".to_string());
        configure(source);
        assert_eq!(proxy_log_backup_count(), 7);
        assert_eq!(upstream_timeout(), 12.5);
        configure(HashMap::new());
        assert_eq!(
            proxy_log_backup_count(),
            config::DEFAULT_PROXY_LOG_BACKUP_COUNT
        );
        assert_eq!(upstream_timeout(), config::DEFAULT_UPSTREAM_TIMEOUT);
    }
}
