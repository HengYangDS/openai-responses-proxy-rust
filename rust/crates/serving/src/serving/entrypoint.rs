//! Private listener composition.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use serde_json::{Map, Value};

use openai_responses_proxy_rust_relay::relay as relay_api;
use openai_responses_proxy_rust_runtime::config as runtime_config;
use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::identity as product_identity;

use super::control;
use super::identity::{self, LoadedPayloadIdentity};
use super::roles;
use super::server::{self, ResilientProxyServer};

/// The validated process bootstrap: executable path and loaded payload identity.
#[derive(Clone, Debug)]
pub struct Bootstrap {
    /// The executable path used for the payload identity.
    pub executable: PathBuf,
    /// The frozen serving payload identity.
    pub payload: LoadedPayloadIdentity,
}

static PROCESS: OnceLock<Bootstrap> = OnceLock::new();

/// The validated runtime environment and its relay context for one listener process.
#[derive(Debug)]
pub struct Configured {
    context: Arc<relay_api::RelayContext>,
    source: HashMap<String, String>,
}

/// Build the relay context from the validated native runtime environment.
#[must_use]
pub fn configure(source: HashMap<String, String>) -> Configured {
    let context = relay_api::RelayContext::from_source(source.clone());
    Configured { context, source }
}

fn log_line(line: &str) {
    use std::io::Write;
    let line = openai_responses_proxy_rust_runtime::bounded_log::operational_line("INFO", line);
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

fn payload() -> Option<LoadedPayloadIdentity> {
    PROCESS.get().map(|bootstrap| bootstrap.payload.clone())
}

/// The loaded serving payload digest, once `run` has bootstrapped the process.
#[must_use]
pub fn loaded_serving_payload_sha256() -> Option<String> {
    payload().map(|payload| payload.serving_payload_sha256)
}

/// The loaded release receipt digest, once `run` has bootstrapped the process.
#[must_use]
pub fn release_receipt_sha256() -> Option<String> {
    payload().map(|payload| payload.release_receipt_sha256)
}

/// The loaded payload manifest digest, once `run` has bootstrapped the process.
#[must_use]
pub fn payload_manifest_sha256() -> Option<String> {
    payload().map(|payload| payload.manifest_sha256)
}

/// The loaded release version, or `0+unknown` until `run` bootstraps the process.
#[must_use]
pub fn release_version() -> String {
    payload().map_or_else(|| "0+unknown".to_string(), |payload| payload.release)
}

fn server_bindings(context: &Arc<relay_api::RelayContext>) -> server::Bindings {
    let status_context = Arc::clone(context);
    server::Bindings {
        control: control::Bindings {
            runtime_status: Arc::new(move || runtime_status(&status_context)),
        },
        server_version: format!("{}/{}", product_identity::PRODUCT_SLUG, release_version()),
        context: Arc::clone(context),
    }
}

fn listener_port(source: &HashMap<String, String>) -> errors::Result<i64> {
    runtime_config::listener_port(source).map(|port| port.get())
}

fn runtime_identity() -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("pid".to_string(), Value::from(std::process::id()));
    out.insert("accepting".to_string(), Value::Bool(true));
    out.insert("draining".to_string(), Value::Bool(false));
    out.insert(
        "payload_manifest_sha256".to_string(),
        payload_manifest_sha256()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    out
}

/// The runtime status map for the status route, empty when status rendering fails.
pub fn runtime_status(context: &Arc<relay_api::RelayContext>) -> Map<String, Value> {
    let admission = context.snapshot();
    let runtime_identity = Value::Object(runtime_identity());
    let resolver = context.resolver_status();
    match context.status(
        release_version(),
        loaded_serving_payload_sha256(),
        release_receipt_sha256(),
        admission,
        runtime_identity,
        resolver,
    ) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Freeze the loaded payload identity for the running executable.
pub fn bootstrap(executable: Option<PathBuf>) -> errors::Result<Bootstrap> {
    let selected = match executable {
        Some(executable) => executable,
        None => roles::current_executable()?,
    };
    let loaded = identity::freeze_loaded_payload(&selected).ok_or_else(|| {
        errors::labelled(
            errors::RUNTIME_STATE,
            "installed payload identity is unavailable",
        )
    })?;
    if identity::freeze_loaded_payload(&selected) != Some(loaded.clone()) {
        return Err(errors::labelled(
            errors::RUNTIME_STATE,
            "installed payload identity changed during startup",
        ));
    }
    Ok(Bootstrap {
        executable: selected,
        payload: loaded,
    })
}

/// Create the loopback server bound to `address`, or the configured listener address.
pub fn create_server(
    address: Option<(String, i64)>,
    configured: &Configured,
) -> errors::Result<ResilientProxyServer> {
    let address = match address {
        Some(address) => address,
        None => (
            runtime_config::listener_host().to_string(),
            listener_port(&configured.source)
                .map_err(|error| errors::labelled(errors::CONFIGURATION, &error.to_string()))?,
        ),
    };
    ResilientProxyServer::new(address, server_bindings(&configured.context), true)
}

/// Run the listener process: bootstrap, bind, install signal shutdown and serve until closed; returns the process exit code.
pub fn run(configured: Configured) -> i32 {
    match bootstrap(None) {
        Ok(bootstrap) => {
            let _ = PROCESS.set(bootstrap);
        }
        Err(error) => {
            let class = error.class();
            let class = class.rsplit('.').next().unwrap_or(class);
            log_line(&format!("event=payload_identity_error exception={class}"));
            return 2;
        }
    }
    let host = runtime_config::listener_host();
    let port = match listener_port(&configured.source) {
        Ok(port) => port,
        Err(_) => {
            log_line(&format!(
                "event=configuration_error exception={}",
                errors::CONFIGURATION
            ));
            return 2;
        }
    };
    log_line(&format!("event=listener_starting listener={host}:{port}"));
    let server = match create_server(None, &configured) {
        Ok(server) => Arc::new(server),
        Err(error) => {
            let class = error.class();
            log_line(&format!(
                "event=listener_bind_failed listener={host}:{port} exception={class}"
            ));
            return 2;
        }
    };
    install_signal_shutdown(&server);
    server.serve_forever();
    server.server_close();
    0
}

#[cfg(unix)]
fn install_signal_shutdown(server: &Arc<ResilientProxyServer>) {
    use signal_hook::consts::signal::{SIGINT, SIGTERM};
    use signal_hook::iterator::Signals;

    let Ok(mut signals) = Signals::new([SIGINT, SIGTERM]) else {
        log_line("event=signal_handler_unavailable");
        return;
    };
    let server = Arc::clone(server);
    if std::thread::Builder::new()
        .name("responses-proxy-signals".to_string())
        .spawn(move || {
            if signals.forever().next().is_some() {
                server.server_close();
            }
        })
        .is_err()
    {
        log_line("event=signal_thread_unavailable");
    }
}

#[cfg(not(unix))]
fn install_signal_shutdown(_: &Arc<ResilientProxyServer>) {}
