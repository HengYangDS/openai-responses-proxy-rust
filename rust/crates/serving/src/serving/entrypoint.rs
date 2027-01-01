//! Private listener composition.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::{Map, Value};

use openai_responses_proxy_rust_relay::relay as relay_api;
use openai_responses_proxy_rust_runtime::config as runtime_config;
use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::identity as product_identity;

use super::control;
use super::identity::{self, LoadedPayloadIdentity};
use super::roles;
use super::server::{self, ResilientProxyServer};

#[derive(Clone, Debug)]
pub struct Bootstrap {
    pub executable: PathBuf,
    pub payload: LoadedPayloadIdentity,
}

static PROCESS: LazyLock<Mutex<Option<Bootstrap>>> = LazyLock::new(|| Mutex::new(None));
static CONFIGURED_SOURCE: LazyLock<Mutex<Option<HashMap<String, String>>>> =
    LazyLock::new(|| Mutex::new(None));

/// Install the validated native runtime environment at the composition boundary.
pub fn configure(source: HashMap<String, String>) {
    relay_api::configure_runtime(source.clone());
    if let Ok(mut configured) = CONFIGURED_SOURCE.lock() {
        *configured = Some(source);
    }
}

fn environment_source() -> HashMap<String, String> {
    CONFIGURED_SOURCE
        .lock()
        .ok()
        .and_then(|configured| configured.clone())
        .unwrap_or_else(|| std::env::vars().collect())
}

fn log_line(line: &str) {
    use std::io::Write;
    let line = openai_responses_proxy_rust_runtime::bounded_log::operational_line("INFO", line);
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

fn payload() -> Option<LoadedPayloadIdentity> {
    PROCESS
        .lock()
        .ok()
        .and_then(|process| process.as_ref().map(|bootstrap| bootstrap.payload.clone()))
}

pub fn loaded_serving_payload_sha256() -> Option<String> {
    payload().map(|payload| payload.serving_payload_sha256)
}

pub fn release_receipt_sha256() -> Option<String> {
    payload().map(|payload| payload.release_receipt_sha256)
}

pub fn payload_manifest_sha256() -> Option<String> {
    payload().map(|payload| payload.manifest_sha256)
}

pub fn release_version() -> String {
    payload().map_or_else(|| "0+unknown".to_string(), |payload| payload.release)
}

fn server_bindings() -> server::Bindings {
    server::Bindings {
        control: control::Bindings {
            runtime_status: Arc::new(runtime_status),
        },
        server_version: format!("{}/{}", product_identity::PRODUCT_SLUG, release_version()),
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

pub fn runtime_status() -> Map<String, Value> {
    let admission = relay_api::snapshot();
    let runtime_identity = Value::Object(runtime_identity());
    let resolver = relay_api::resolver_status();
    match relay_api::status(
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

pub fn create_server(address: Option<(String, i64)>) -> errors::Result<ResilientProxyServer> {
    let address = match address {
        Some(address) => address,
        None => (
            runtime_config::listener_host().to_string(),
            listener_port(&environment_source())
                .map_err(|error| errors::labelled(errors::CONFIGURATION, &error.to_string()))?,
        ),
    };
    ResilientProxyServer::new(address, server_bindings(), true)
}

pub fn run() -> i32 {
    match bootstrap(None) {
        Ok(bootstrap) => {
            if let Ok(mut process) = PROCESS.lock() {
                *process = Some(bootstrap);
            }
        }
        Err(error) => {
            let class = error.class();
            let class = class.rsplit('.').next().unwrap_or(class);
            log_line(&format!("event=payload_identity_error exception={class}"));
            return 2;
        }
    }
    let host = runtime_config::listener_host();
    let source = environment_source();
    let port = match listener_port(&source) {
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
    let server = match create_server(None) {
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
