//! Process-local settings owned by the relay, matching the original's defaults.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub const UPSTREAM_TIMEOUT: f64 = 900.0;
pub const UPSTREAM_READ_TIMEOUT: f64 = 240.0;
pub const REQUEST_BODY_MAX_BYTES: i64 = 64 * 1024 * 1024;
pub const REQUEST_BODY_TIMEOUT: f64 = 30.0;
pub const SSE_BUFFER_MAX_BYTES: i64 = 64 * 1024 * 1024;
pub const CATALOG_TIMEOUT: f64 = 30.0;
pub const CATALOG_MAX_BYTES: i64 = 8 * 1024 * 1024;
pub const RESPONSE_FAILED_COMPACTION_BUDGET: i64 = 512 * 1024;
pub const RESPONSE_FAILED_MAX_STAGES: i64 = 3;
pub const LARGE_REQUEST_BYTES: usize = 400_000;
pub const LOCAL_CLIENT_REFUSAL_LOG_SECONDS: f64 = 60.0;
pub const PROXY_LOG_MAX_BYTES: i64 = 4 * 1024 * 1024;
pub const PROXY_LOG_BACKUP_COUNT: i64 = 3;

static CONFIGURED_SOURCE: LazyLock<Mutex<Option<HashMap<String, String>>>> =
    LazyLock::new(|| Mutex::new(None));

pub fn configure(source: HashMap<String, String>) {
    if let Ok(mut configured) = CONFIGURED_SOURCE.lock() {
        *configured = Some(source);
    }
}

fn env_value(name: &str) -> Option<String> {
    let configured = CONFIGURED_SOURCE
        .lock()
        .ok()
        .and_then(|source| source.as_ref().and_then(|map| map.get(name).cloned()));
    configured
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

/// The proxy log path, from the product's environment override or its state directory.
pub fn proxy_log_path() -> std::path::PathBuf {
    if let Some(override_path) = env_value("OPENAI_RESPONSES_PROXY_RUST_PROXY_LOG")
        && override_path.starts_with('/')
    {
        return std::path::PathBuf::from(override_path);
    }
    let state = env_value("OPENAI_RESPONSES_PROXY_RUST_STATE_HOME").filter(|p| p.starts_with('/'));
    let root = match state {
        Some(path) => std::path::PathBuf::from(path),
        None => {
            let home = env_value("HOME").unwrap_or_default();
            if cfg!(target_os = "macos") {
                std::path::PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("openai-responses-proxy-rust")
                    .join("state")
            } else {
                let xdg = env_value("XDG_STATE_HOME")
                    .filter(|p| p.starts_with('/'))
                    .unwrap_or_else(|| format!("{home}/.local/state"));
                std::path::PathBuf::from(xdg).join("openai-responses-proxy-rust")
            }
        }
    };
    root.join("proxy.log")
}
