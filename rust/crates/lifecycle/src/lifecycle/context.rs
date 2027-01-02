//! One portable projection of an installed native product runtime.

use openai_responses_proxy_rust_runtime::errors;
use std::collections::HashMap;

use sha2::{Digest, Sha256};

use openai_responses_proxy_rust_runtime::{config, identity};

use super::encoded;

/// The service identifier from the product identity.
pub const SERVICE_ID: &str = identity::SERVICE_ID;
/// The default listener port.
pub const DEFAULT_PORT: i64 = config::DEFAULT_PORT;

/// One installation's paths and validated limits.
#[derive(Clone, Debug)]
pub struct InstallationContext {
    /// The install root directory.
    pub install_dir: String,
    /// The user command link path.
    pub command: String,
    /// The log directory.
    pub log_dir: String,
    /// The user's home directory.
    pub user_home: String,
    /// The validated listener port.
    pub port: i64,
    /// Proxy log rotation threshold in bytes.
    pub proxy_log_max_bytes: i64,
    /// Retained proxy log backup count.
    pub proxy_log_backup_count: i64,
    /// Watchdog log rotation threshold in bytes.
    pub watchdog_log_max_bytes: i64,
    /// Retained watchdog log backup count.
    pub watchdog_log_backup_count: i64,
    /// Upstream request timeout in seconds.
    pub upstream_timeout: f64,
    /// Upstream read timeout in seconds.
    pub upstream_read_timeout: f64,
    /// Maximum accepted client request body in bytes.
    pub request_body_max_bytes: i64,
    /// Request body read timeout in seconds.
    pub request_body_timeout: f64,
    /// Maximum buffered SSE event data in bytes.
    pub sse_buffer_max_bytes: i64,
    /// Upstream catalog timeout and error-reply write timeout in seconds.
    pub catalog_timeout: f64,
    /// Maximum accepted upstream catalog size in bytes.
    pub catalog_max_bytes: i64,
    /// Watchdog check interval in seconds.
    pub watchdog_interval: f64,
    /// Maximum watchdog backoff in seconds.
    pub watchdog_max_backoff: f64,
    /// Byte budget for compacting a failed response.
    pub response_failed_compaction_budget: i64,
    /// Number of failed-response compaction stages.
    pub response_failed_max_stages: i64,
}

/// An installation context bound to one executable path.
#[derive(Clone, Debug)]
pub struct RuntimeContext {
    /// The installation context.
    pub context: InstallationContext,
    /// The executable path within the payload.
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

/// The service id for an install directory; the canonical data dir uses the bare id and other dirs a hashed suffix.
#[must_use]
pub fn service_id(install_dir: &str) -> String {
    let installed = encoded::abspath(std::path::Path::new(install_dir))
        .to_string_lossy()
        .into_owned();
    let environment = process_environment();
    let canonical = encoded::abspath(std::path::Path::new(&config::default_data_dir(Some(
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
    /// The service id for this installation's install directory.
    #[must_use]
    pub fn service_id(&self) -> String {
        service_id(&self.install_dir)
    }

    /// Bind this installation context to an executable path.
    #[must_use]
    pub fn for_executable(&self, executable: String) -> RuntimeContext {
        RuntimeContext {
            context: self.clone(),
            executable,
        }
    }
}

impl RuntimeContext {
    /// The payload directory of the bound executable (two levels above it).
    #[must_use]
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

/// Validate a port number in `1..=MAX_TCP_PORT`.
pub fn validate_port(port: i64) -> errors::Result<i64> {
    if !(1..=config::MAX_TCP_PORT).contains(&port) {
        return Err(encoded::install_error(
            "port must be an integer in 1..65535",
        ));
    }
    Ok(port)
}

/// Validate a retention value within `minimum..=maximum`.
pub fn validate_log_retention(
    value: i64,
    name: &str,
    minimum: i64,
    maximum: i64,
) -> errors::Result<i64> {
    if !(minimum..=maximum).contains(&value) {
        return Err(encoded::install_error(format!(
            "{name} must be an integer in {minimum}..{maximum}"
        )));
    }
    Ok(value)
}

impl InstallationContext {
    /// Build an installation context from the process environment, validating the port and log retention arguments and applying the selected runtime configuration.
    pub fn create(
        port: i64,
        proxy_log_max_bytes: i64,
        proxy_log_backup_count: i64,
        watchdog_log_max_bytes: i64,
        watchdog_log_backup_count: i64,
    ) -> errors::Result<Self> {
        let environment = process_environment();
        let home = config::home_dir();
        let mut context = Self {
            user_home: home.clone(),
            install_dir: config::data_dir(&environment),
            command: super::command::path(&home).to_string_lossy().into_owned(),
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
        let settings =
            config::load(&projected).map_err(|error| encoded::install_error(error.to_string()))?;
        context.request_body_max_bytes = settings.request_body_max_bytes;
        context.request_body_timeout = settings.request_body_timeout.get();
        context.sse_buffer_max_bytes = settings.sse_buffer_max_bytes;
        context.catalog_timeout = settings.catalog_timeout.get();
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
            "InstallError: port must be an integer in 1..65535"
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
