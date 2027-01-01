//! Bounded secret-safe operational logging.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::clock;
use super::context;
use super::settings;
use openai_responses_proxy_rust_runtime::errors;

pub(crate) struct Throttle {
    seconds: f64,
    state: Mutex<(Option<f64>, i64)>,
}

impl Throttle {
    pub(crate) fn new(seconds: f64) -> Self {
        Self {
            seconds,
            state: Mutex::new((None, 0)),
        }
    }

    pub(crate) fn admit(&self) -> i64 {
        let mut state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.1 += 1;
        let now = clock::monotonic();
        if let Some(last) = state.0
            && now - last < self.seconds
        {
            return 0;
        }
        let count = state.1;
        state.1 = 0;
        state.0 = Some(now);
        count
    }
}

/// Extract the path from a URL for the subset the log path sanitizer reads.
fn urlsplit_path(value: &str) -> Option<String> {
    let cleaned: String = value
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut rest: &str = &cleaned;
    if let Some(colon) = rest.find(':') {
        let scheme = &rest[..colon];
        let valid = !scheme.is_empty()
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if valid {
            rest = &rest[colon + 1..];
        }
    }
    if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        let netloc = &after[..end];
        if netloc.contains('[')
            && (!netloc.contains(']')
                || netloc.split_once(']').is_some_and(|(_, t)| t.contains('[')))
        {
            return None;
        }
        rest = &after[end..];
    }
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

pub(crate) fn safe_request_path(value: &str) -> String {
    let Some(path) = urlsplit_path(value) else {
        return "/invalid-path".to_string();
    };
    if !path.starts_with('/') {
        return "/invalid-path".to_string();
    }
    let replaced: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '/' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    replaced.chars().take(192).collect()
}

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Write one bounded secret-safe operational line to the configured log file.
/// Writes only when the runtime configuration supplied an explicit `PROXY_LOG` path.
pub(crate) fn log(message: &str) {
    let Some(path) = settings::proxy_log_path() else {
        return;
    };
    let line = openai_responses_proxy_rust_runtime::bounded_log::redact(message, None);
    let payload = format!(
        "{}\n",
        openai_responses_proxy_rust_runtime::bounded_log::operational_line("INFO", &line)
    );
    let _ = context::current()
        .log_bytes
        .fetch_add(payload.len() as u64, Ordering::Relaxed);
    let _guard = match LOG_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let _ = append_line(&path, &payload);
}

fn append_line(path: &PathBuf, payload: &str) -> errors::Result<()> {
    let max_bytes = settings::proxy_log_max_bytes();
    let backup_count = settings::proxy_log_backup_count();
    let _ = openai_responses_proxy_rust_runtime::bounded_log::rotate(
        path,
        payload.len() as i64,
        max_bytes,
        backup_count,
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| errors::labelled(errors::IO, &e.to_string()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| errors::labelled(errors::IO, &e.to_string()))?;
    file.write_all(payload.as_bytes())
        .map_err(|e| errors::labelled(errors::IO, &e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openai_responses_proxy_rust_runtime::config;
    use std::collections::HashMap;

    #[test]
    fn log_writes_only_with_an_injected_path() {
        let context = context::RelayContext::from_source(HashMap::new());
        let scope = context::scope(&context);
        let before = context.log_bytes.load(Ordering::Relaxed);
        log("unconfigured operational line");
        assert_eq!(context.log_bytes.load(Ordering::Relaxed), before);

        let dir = std::env::temp_dir().join(format!(
            "openai-responses-proxy-rust-log-test-{}",
            std::process::id()
        ));
        let path = dir.join("proxy.log");
        let _ = std::fs::remove_dir_all(&dir);
        let mut source = HashMap::new();
        source.insert(
            config::environment_key("proxy_log"),
            path.to_string_lossy().into_owned(),
        );
        let configured = context::RelayContext::from_source(source);
        let configured_scope = context::scope(&configured);
        log("injected operational line");
        assert!(configured.log_bytes.load(Ordering::Relaxed) > before);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("injected operational line"), "{written}");
        assert!(written.contains(" level=INFO "), "{written}");
        assert!(
            written
                .trim_end()
                .ends_with("Z level=INFO injected operational line"),
            "{written}"
        );
        drop(configured_scope);
        drop(scope);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_without_an_absolute_proxy_log_path_writes_nothing() {
        for source in [
            HashMap::from([(
                config::environment_key("proxy_log_backup_count"),
                "3".to_string(),
            )]),
            HashMap::from([(
                config::environment_key("proxy_log"),
                "relative.log".to_string(),
            )]),
        ] {
            let context = context::RelayContext::from_source(source);
            let _scope = context::scope(&context);
            let before = context.log_bytes.load(Ordering::Relaxed);
            log("path-less operational line");
            assert_eq!(context.log_bytes.load(Ordering::Relaxed), before);
        }
    }
}
