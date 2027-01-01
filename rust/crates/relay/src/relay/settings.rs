//! Relay settings, loaded from the validated runtime configuration.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use openai_responses_proxy_rust_runtime::config::{self, Seconds, Settings};

/// Relay policy that is not part of the runtime configuration.
pub(crate) const LARGE_REQUEST_BYTES: usize = 400_000;
pub(crate) const LOCAL_CLIENT_REFUSAL_LOG_SECONDS: f64 = 60.0;

pub(crate) struct RelaySettings {
    settings: Arc<Settings>,
    proxy_log: Option<PathBuf>,
}

fn defaults() -> Arc<Settings> {
    Arc::new(config::load(&HashMap::new()).expect("built-in runtime defaults are valid"))
}

impl RelaySettings {
    /// Load the runtime configuration; an invalid source keeps the built-in defaults.
    /// Only an absolute `PROXY_LOG` entry enables the operational log file.
    pub(crate) fn from_source(source: &HashMap<String, String>) -> Self {
        let parsed = config::load(source);
        let proxy_log = if parsed.is_ok() {
            source
                .get(&config::environment_key("proxy_log"))
                .filter(|value| value.starts_with('/'))
                .map(PathBuf::from)
        } else {
            None
        };
        let settings = parsed.map(Arc::new).unwrap_or_else(|_| defaults());
        Self {
            settings,
            proxy_log,
        }
    }

    pub(crate) fn upstream_timeout(&self) -> Seconds {
        self.settings.upstream_timeout
    }

    pub(crate) fn upstream_read_timeout(&self) -> Seconds {
        self.settings.upstream_read_timeout
    }

    pub(crate) fn request_body_max_bytes(&self) -> i64 {
        self.settings.request_body_max_bytes
    }

    pub(crate) fn request_body_timeout(&self) -> Seconds {
        self.settings.request_body_timeout
    }

    pub(crate) fn sse_buffer_max_bytes(&self) -> i64 {
        self.settings.sse_buffer_max_bytes
    }

    pub(crate) fn catalog_timeout(&self) -> Seconds {
        self.settings.catalog_timeout
    }

    pub(crate) fn catalog_max_bytes(&self) -> i64 {
        self.settings.catalog_max_bytes
    }

    pub(crate) fn response_failed_compaction_budget(&self) -> i64 {
        self.settings.response_failed_compaction_budget
    }

    pub(crate) fn response_failed_max_stages(&self) -> i64 {
        self.settings.response_failed_max_stages
    }

    pub(crate) fn proxy_log_path(&self) -> Option<PathBuf> {
        self.proxy_log.clone()
    }

    pub(crate) fn proxy_log_max_bytes(&self) -> i64 {
        self.settings.proxy_log.max_bytes
    }

    pub(crate) fn proxy_log_backup_count(&self) -> i64 {
        self.settings.proxy_log.backup_count
    }
}

fn current() -> Arc<super::context::RelayContext> {
    super::context::current()
}

pub(crate) fn upstream_timeout() -> Seconds {
    current().settings.upstream_timeout()
}

pub(crate) fn upstream_read_timeout() -> Seconds {
    current().settings.upstream_read_timeout()
}

pub(crate) fn request_body_max_bytes() -> i64 {
    current().settings.request_body_max_bytes()
}

pub(crate) fn request_body_timeout() -> Seconds {
    current().settings.request_body_timeout()
}

pub(crate) fn sse_buffer_max_bytes() -> i64 {
    current().settings.sse_buffer_max_bytes()
}

pub(crate) fn catalog_timeout() -> Seconds {
    current().settings.catalog_timeout()
}

pub(crate) fn catalog_max_bytes() -> i64 {
    current().settings.catalog_max_bytes()
}

pub(crate) fn response_failed_compaction_budget() -> i64 {
    current().settings.response_failed_compaction_budget()
}

pub(crate) fn response_failed_max_stages() -> i64 {
    current().settings.response_failed_max_stages()
}

pub(crate) fn proxy_log_path() -> Option<PathBuf> {
    current().settings.proxy_log_path()
}

pub(crate) fn proxy_log_max_bytes() -> i64 {
    current().settings.proxy_log_max_bytes()
}

pub(crate) fn proxy_log_backup_count() -> i64 {
    current().settings.proxy_log_backup_count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configure_applies_runtime_settings() {
        let mut source = HashMap::new();
        source.insert(
            config::environment_key("proxy_log_backup_count"),
            "7".to_string(),
        );
        source.insert(
            config::environment_key("upstream_timeout"),
            "12.5".to_string(),
        );
        let settings = RelaySettings::from_source(&source);
        assert_eq!(settings.proxy_log_backup_count(), 7);
        assert_eq!(settings.upstream_timeout().get(), 12.5);
        assert!(settings.proxy_log_path().is_none());
        let defaults = RelaySettings::from_source(&HashMap::new());
        assert_eq!(
            defaults.proxy_log_backup_count(),
            config::DEFAULT_PROXY_LOG_BACKUP_COUNT
        );
        assert_eq!(
            defaults.upstream_timeout().get(),
            config::DEFAULT_UPSTREAM_TIMEOUT
        );
    }

    #[test]
    fn invalid_source_keeps_defaults_and_disables_the_operational_log() {
        let mut source = HashMap::new();
        source.insert(config::environment_key("port"), "0".to_string());
        source.insert(
            config::environment_key("proxy_log"),
            "/tmp/openai-responses-proxy-rust-invalid.log".to_string(),
        );
        let settings = RelaySettings::from_source(&source);
        assert!(settings.proxy_log_path().is_none());
        assert_eq!(
            settings.proxy_log_backup_count(),
            config::DEFAULT_PROXY_LOG_BACKUP_COUNT
        );
    }
}
