//! Process-local relay settings, loaded from the validated runtime configuration.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use openai_responses_proxy_rust_runtime::config::{self, Seconds, Settings};

/// Relay policy that is not part of the runtime configuration.
pub(crate) const LARGE_REQUEST_BYTES: usize = 400_000;
pub(crate) const LOCAL_CLIENT_REFUSAL_LOG_SECONDS: f64 = 60.0;

struct RelaySettings {
    settings: Arc<Settings>,
    proxy_log: Option<PathBuf>,
}

static SETTINGS: LazyLock<Mutex<Option<RelaySettings>>> = LazyLock::new(|| Mutex::new(None));

fn defaults() -> Arc<Settings> {
    Arc::new(config::load(&HashMap::new()).expect("built-in runtime defaults are valid"))
}

/// Apply the runtime configuration; an invalid source keeps the previous settings.
/// Only an absolute `PROXY_LOG` entry enables the operational log file.
pub(crate) fn configure(source: HashMap<String, String>) {
    let proxy_log = source
        .get(&config::environment_key("proxy_log"))
        .filter(|value| value.starts_with('/'))
        .map(PathBuf::from);
    if let Ok(settings) = config::load(&source)
        && let Ok(mut current) = SETTINGS.lock()
    {
        *current = Some(RelaySettings {
            settings: Arc::new(settings),
            proxy_log,
        });
    }
}

fn current() -> Arc<Settings> {
    SETTINGS
        .lock()
        .ok()
        .and_then(|settings| settings.as_ref().map(|relay| Arc::clone(&relay.settings)))
        .unwrap_or_else(defaults)
}

pub(crate) fn upstream_timeout() -> Seconds {
    current().upstream_timeout
}

pub(crate) fn upstream_read_timeout() -> Seconds {
    current().upstream_read_timeout
}

pub(crate) fn request_body_max_bytes() -> i64 {
    current().request_body_max_bytes
}

pub(crate) fn request_body_timeout() -> Seconds {
    current().request_body_timeout
}

pub(crate) fn sse_buffer_max_bytes() -> i64 {
    current().sse_buffer_max_bytes
}

pub(crate) fn catalog_timeout() -> Seconds {
    current().catalog_timeout
}

pub(crate) fn catalog_max_bytes() -> i64 {
    current().catalog_max_bytes
}

pub(crate) fn response_failed_compaction_budget() -> i64 {
    current().response_failed_compaction_budget
}

pub(crate) fn response_failed_max_stages() -> i64 {
    current().response_failed_max_stages
}

pub(crate) fn proxy_log_path() -> Option<PathBuf> {
    SETTINGS
        .lock()
        .ok()
        .and_then(|settings| settings.as_ref().and_then(|relay| relay.proxy_log.clone()))
}

pub(crate) fn proxy_log_max_bytes() -> i64 {
    current().proxy_log.max_bytes
}

pub(crate) fn proxy_log_backup_count() -> i64 {
    current().proxy_log.backup_count
}

#[cfg(test)]
pub(crate) static CONFIGURE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configure_applies_runtime_settings() {
        let _guard = CONFIGURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut source = HashMap::new();
        source.insert(
            config::environment_key("proxy_log_backup_count"),
            "7".to_string(),
        );
        source.insert(
            config::environment_key("upstream_timeout"),
            "12.5".to_string(),
        );
        configure(source);
        assert_eq!(proxy_log_backup_count(), 7);
        assert_eq!(upstream_timeout().get(), 12.5);
        assert!(proxy_log_path().is_none());
        configure(HashMap::new());
        assert_eq!(
            proxy_log_backup_count(),
            config::DEFAULT_PROXY_LOG_BACKUP_COUNT
        );
        assert_eq!(upstream_timeout().get(), config::DEFAULT_UPSTREAM_TIMEOUT);
    }
}
