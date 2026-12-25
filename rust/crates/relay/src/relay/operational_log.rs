//! Bounded secret-safe operational logging.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use super::clock;
use super::encoded;
use super::settings;
use crate::runtime::errors;

pub struct Throttle {
    seconds: f64,
    state: Mutex<(Option<f64>, i64)>,
}

impl Throttle {
    pub fn new(seconds: f64) -> Self {
        Self {
            seconds,
            state: Mutex::new((None, 0)),
        }
    }

    pub fn admit(&self) -> i64 {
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

/// `urlsplit(value).path` for the subset the log path sanitizer reads.
fn urlsplit_path(value: &str) -> Result<String, ()> {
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
            return Err(());
        }
        rest = &after[end..];
    }
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    Ok(rest[..end].to_string())
}

pub fn safe_request_path(value: &str) -> String {
    let Ok(path) = urlsplit_path(value) else {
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

pub fn safe_exception_label(exc: Option<&Value>) -> String {
    match exc {
        None => "UnknownError".to_string(),
        Some(Value::Null) => "UnknownError".to_string(),
        Some(value) => encoded::type_name(value),
    }
}

fn looks_like_exception(value: &Value) -> bool {
    encoded::instance_name(value)
        .is_some_and(|name| name.ends_with("Error") || name.ends_with("Exception"))
}

fn int_attribute(value: &Value, name: &str) -> Option<i128> {
    let found = encoded::get_attr(value, name).ok()?;
    encoded::as_int(&found)
}

pub fn safe_exception_context(exc: Option<&Value>) -> String {
    let mut fields = vec![format!("exception={}", safe_exception_label(exc))];
    let reason = exc.and_then(|value| encoded::get_attr(value, "reason").ok());
    let mut target = exc;
    let mut prefix = "";
    if let Some(reason) = &reason
        && looks_like_exception(reason)
    {
        fields.push(format!("reason_exception={}", encoded::type_name(reason)));
        target = Some(reason);
        prefix = "reason_";
    }
    if let Some(value) = target {
        for attribute in ["errno", "verify_code"] {
            if let Some(number) = int_attribute(value, attribute) {
                fields.push(format!("{prefix}{attribute}={number}"));
            }
        }
    }
    fields.join(" ")
}

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LINE_APPEND: AtomicU64 = AtomicU64::new(0);

/// Write one bounded secret-safe operational line to disk and stderr.
pub fn log(message: &str) {
    let line = crate::runtime::bounded_log::redact(message, None);
    let payload = format!("{line}\n");
    let _ = LINE_APPEND.fetch_add(payload.len() as u64, Ordering::Relaxed);
    let _guard = match LOG_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let path = settings::proxy_log_path();
    let _ = append_line(&path, &payload);
    let _ = std::io::stderr().write_all(payload.as_bytes());
}

fn append_line(path: &PathBuf, payload: &str) -> Result<(), String> {
    let max_bytes = settings::proxy_log_max_bytes();
    let backup_count = settings::proxy_log_backup_count();
    let _ =
        crate::runtime::bounded_log::rotate(path, payload.len() as i64, max_bytes, backup_count)?;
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
