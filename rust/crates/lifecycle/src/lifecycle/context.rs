//! One portable projection of an installed native product runtime, ported from `context.py`.

use std::collections::HashMap;

use sha2::{Digest, Sha256};

use openai_responses_proxy_rust_runtime::{config, identity};

use super::py;

pub const SERVICE_ID: &str = identity::SERVICE_ID;
pub const DEFAULT_PORT: i64 = config::DEFAULT_PORT;

#[derive(Clone, Debug)]
pub struct InstallationContext {
    pub install_dir: String,
    pub command: String,
    pub log_dir: String,
    pub user_home: String,
    pub port: i64,
    pub proxy_log_max_bytes: i64,
    pub proxy_log_backup_count: i64,
    pub watchdog_log_max_bytes: i64,
    pub watchdog_log_backup_count: i64,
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

#[derive(Clone, Debug)]
pub struct RuntimeContext {
    pub context: InstallationContext,
    pub executable: String,
}

impl std::ops::Deref for RuntimeContext {
    type Target = InstallationContext;

    fn deref(&self) -> &Self::Target {
        &self.context
    }
}

fn process_environment() -> HashMap<String, String> {
    std::env::vars().collect()
}

/// Port of `service_id` (`context.py:22`).
pub fn service_id(install_dir: &str) -> String {
    let installed = py::abspath(std::path::Path::new(install_dir))
        .to_string_lossy()
        .into_owned();
    let environment = process_environment();
    let canonical = py::abspath(std::path::Path::new(&config::default_data_dir(Some(
        &environment,
    ))))
    .to_string_lossy()
    .into_owned();
    if installed == canonical {
        return SERVICE_ID.to_string();
    }
    let mut digest = Sha256::new();
    digest.update(installed.as_bytes());
    let hex = format!("{:x}", digest.finalize());
    format!("{SERVICE_ID}.{}", &hex[..12])
}

impl InstallationContext {
    pub fn service_id(&self) -> String {
        service_id(&self.install_dir)
    }

    pub fn for_executable(&self, executable: String) -> RuntimeContext {
        RuntimeContext {
            context: self.clone(),
            executable,
        }
    }
}

impl RuntimeContext {
    pub fn payload_dir(&self) -> String {
        let path = std::path::Path::new(&self.executable);
        path.parent()
            .and_then(|parent| parent.parent())
            .map(|parent| {
                let text = parent.to_string_lossy();
                if text.is_empty() {
                    ".".to_string()
                } else {
                    text.into_owned()
                }
            })
            .unwrap_or_else(|| ".".to_string())
    }
}

/// Port of `validate_port` (`context.py:90`).
pub fn validate_port(port: i64) -> Result<i64, String> {
    if !(1..=config::MAX_TCP_PORT).contains(&port) {
        return Err(py::install_error("port must be an integer in 1..65535"));
    }
    Ok(port)
}

/// Port of `validate_log_retention` (`context.py:97`).
pub fn validate_log_retention(
    value: i64,
    name: &str,
    minimum: i64,
    maximum: i64,
) -> Result<i64, String> {
    if !(minimum..=maximum).contains(&value) {
        return Err(py::install_error(format!(
            "{name} must be an integer in {minimum}..{maximum}"
        )));
    }
    Ok(value)
}

impl InstallationContext {
    /// Port of `create` (`context.py:104`).
    pub fn create(
        port: i64,
        proxy_log_max_bytes: i64,
        proxy_log_backup_count: i64,
        watchdog_log_max_bytes: i64,
        watchdog_log_backup_count: i64,
    ) -> Result<Self, String> {
        let environment = process_environment();
        let home = config::home_dir();
        let mut context = Self {
            user_home: home.clone(),
            install_dir: config::data_dir(&environment),
            command: super::command::path(&home, &serde_json::json!({}))?
                .to_string_lossy()
                .into_owned(),
            log_dir: config::state_dir(&environment),
            port: validate_port(port)?,
            proxy_log_max_bytes: validate_log_retention(
                proxy_log_max_bytes,
                "proxy log max bytes",
                4 * 1024,
                64 * 1024 * 1024,
            )?,
            proxy_log_backup_count: validate_log_retention(
                proxy_log_backup_count,
                "proxy log backup count",
                0,
                10,
            )?,
            watchdog_log_max_bytes: validate_log_retention(
                watchdog_log_max_bytes,
                "watchdog log max bytes",
                4 * 1024,
                64 * 1024 * 1024,
            )?,
            watchdog_log_backup_count: validate_log_retention(
                watchdog_log_backup_count,
                "watchdog log backup count",
                0,
                10,
            )?,
            upstream_timeout: config::DEFAULT_UPSTREAM_TIMEOUT,
            upstream_read_timeout: config::DEFAULT_UPSTREAM_READ_TIMEOUT,
            request_body_max_bytes: config::DEFAULT_REQUEST_BODY_MAX_BYTES,
            request_body_timeout: config::DEFAULT_REQUEST_BODY_TIMEOUT,
            sse_buffer_max_bytes: config::DEFAULT_SSE_BUFFER_MAX_BYTES,
            catalog_timeout: config::DEFAULT_CATALOG_TIMEOUT,
            catalog_max_bytes: config::DEFAULT_CATALOG_MAX_BYTES,
            watchdog_interval: config::DEFAULT_WATCHDOG_INTERVAL,
            watchdog_max_backoff: config::DEFAULT_WATCHDOG_MAX_BACKOFF,
            response_failed_compaction_budget: config::DEFAULT_RESPONSE_FAILED_COMPACTION_BUDGET,
            response_failed_max_stages: config::DEFAULT_RESPONSE_FAILED_MAX_STAGES,
        };
        let selected = super::generation::selected_context(&context)?;
        let carrier = selected.as_ref().map(super::runtime_spec::path);
        let mut projected = HashMap::new();
        for (key, value) in std::env::vars() {
            projected.insert(key, value);
        }
        if let Some(carrier) = carrier
            && carrier.exists()
        {
            let environment = super::runtime_spec::environment(&carrier)?;
            if let Some(map) = environment.as_object() {
                for (key, value) in map {
                    if let Some(text) = value.as_str() {
                        projected.insert(key.clone(), text.to_string());
                    }
                }
            }
        }
        let settings = config::load(&projected).map_err(py::install_error)?;
        context.request_body_max_bytes = settings.request_body_max_bytes;
        context.request_body_timeout = settings.request_body_timeout;
        context.sse_buffer_max_bytes = settings.sse_buffer_max_bytes;
        context.catalog_timeout = settings.catalog_timeout;
        context.catalog_max_bytes = settings.catalog_max_bytes;
        Ok(context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_port_accepts_only_real_tcp_ports() {
        assert_eq!(validate_port(1).unwrap(), 1);
        assert_eq!(validate_port(65535).unwrap(), 65535);
        assert_eq!(
            validate_port(0).unwrap_err(),
            "openai_responses_proxy_rust.errors.InstallError: port must be an integer in 1..65535"
        );
    }

    #[test]
    fn payload_dir_is_two_levels_above_the_executable() {
        let context = InstallationContext {
            install_dir: "/opt/control".to_string(),
            command: "/usr/local/bin/openai-responses-proxy-rust".to_string(),
            log_dir: "/var/log/proxy".to_string(),
            user_home: "/home/alice".to_string(),
            port: 8792,
            proxy_log_max_bytes: 4194304,
            proxy_log_backup_count: 3,
            watchdog_log_max_bytes: 524288,
            watchdog_log_backup_count: 2,
            upstream_timeout: 900.0,
            upstream_read_timeout: 240.0,
            request_body_max_bytes: 67108864,
            request_body_timeout: 30.0,
            sse_buffer_max_bytes: 67108864,
            catalog_timeout: 30.0,
            catalog_max_bytes: 8388608,
            watchdog_interval: 15.0,
            watchdog_max_backoff: 120.0,
            response_failed_compaction_budget: 524288,
            response_failed_max_stages: 3,
        };
        let runtime = context.for_executable("/opt/control/generations/a/bin/proxy".to_string());
        assert_eq!(runtime.payload_dir(), "/opt/control/generations/a");
    }
}
