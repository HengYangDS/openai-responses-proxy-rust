//! Private listener composition, ported from `serving/entrypoint.py`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::{Map, Value};

use openai_responses_proxy_rust_relay::relay as relay_api;
use openai_responses_proxy_rust_runtime::config as runtime_config;
use openai_responses_proxy_rust_runtime::identity as product_identity;

use super::control;
use super::handoff::protocol::Listener;
use super::handoff::transaction as handoff;
use super::identity::{self, LoadedPayloadIdentity};
use super::roles;
use super::server::{self, ResilientProxyServer};

#[derive(Clone)]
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
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

fn payload() -> Option<LoadedPayloadIdentity> {
    PROCESS
        .lock()
        .ok()
        .and_then(|process| process.as_ref().map(|bootstrap| bootstrap.payload.clone()))
}

/// Port of `loaded_serving_payload_sha256` (`serving/entrypoint.py:61`).
pub fn loaded_serving_payload_sha256() -> Option<String> {
    payload().map(|payload| payload.serving_payload_sha256)
}

/// Port of `release_receipt_sha256` (`serving/entrypoint.py:67`).
pub fn release_receipt_sha256() -> Option<String> {
    payload().map(|payload| payload.release_receipt_sha256)
}

/// Port of `payload_manifest_sha256` (`serving/entrypoint.py:73`).
pub fn payload_manifest_sha256() -> Option<String> {
    payload().map(|payload| payload.manifest_sha256)
}

/// Port of `release_version` (`serving/entrypoint.py:79`).
pub fn release_version() -> String {
    payload().map_or_else(|| "0+unknown".to_string(), |payload| payload.release)
}

fn server_bindings() -> server::Bindings {
    server::Bindings {
        control: control::Bindings {
            runtime_status: Arc::new(runtime_status),
            handoff_context: Arc::new(handoff_context),
        },
        server_version: format!("{}/{}", product_identity::PRODUCT_SLUG, release_version()),
    }
}

fn selected_committed_payload(executable: &Path) -> Option<LoadedPayloadIdentity> {
    let selected = identity::selected_payload_executable(executable).ok()?;
    identity::committed_payload(&selected)
}

fn state_dir() -> PathBuf {
    PathBuf::from(runtime_config::state_dir(&environment_source()))
}

fn listener_port(source: &HashMap<String, String>) -> Result<i64, String> {
    runtime_config::listener_port(source)
}

fn handoff_context() -> handoff::Context {
    let executable = PROCESS
        .lock()
        .ok()
        .and_then(|process| {
            process
                .as_ref()
                .map(|bootstrap| bootstrap.executable.clone())
        })
        .unwrap_or_else(|| roles::current_executable().unwrap_or_default());
    let successor_executable = executable.clone();
    let committed_executable = executable.clone();
    handoff::Context {
        executable: executable.clone(),
        state_root: state_dir(),
        successor_executable: Arc::new(move || {
            identity::selected_payload_executable(&successor_executable)
                .map_err(|error| error.to_string())
        }),
        release_version: Arc::new(release_version),
        serving_payload_sha256: Arc::new(loaded_serving_payload_sha256),
        release_receipt_sha256: Arc::new(release_receipt_sha256),
        payload_manifest_sha256: Arc::new(payload_manifest_sha256),
        committed_payload: Arc::new(move || selected_committed_payload(&committed_executable)),
        response_gate_lock: Arc::new(Mutex::new(())),
        active_responses: Arc::new(|| relay_api::active_responses().unwrap_or(0)),
        active_handlers: Arc::new(|| relay_api::active_handlers().unwrap_or(0)),
        log: Arc::new(log_line),
        spawn_process: None,
        server_factory: Arc::new(|listener| match listener {
            Listener::Bound(listener) => {
                ResilientProxyServer::from_listener(listener, server_bindings())
            }
            Listener::Inherited { .. } => Err(handoff::handoff_error(
                "inherited listener fd cannot be adopted without unsafe code",
            )),
        }),
    }
}

/// Port of `runtime_status` (`serving/entrypoint.py:128`).
pub fn runtime_status() -> Map<String, Value> {
    let admission = relay_api::snapshot().unwrap_or(Value::Null);
    let runtime_identity = Value::Object(handoff::runtime_identity(&handoff_context()));
    let resolver = relay_api::resolver_status().unwrap_or(Value::Null);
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

/// Port of `bootstrap` (`serving/entrypoint.py:36`).
pub fn bootstrap(executable: Option<PathBuf>) -> Result<Bootstrap, String> {
    let selected = match executable {
        Some(executable) => executable,
        None => roles::current_executable()?,
    };
    let loaded = identity::freeze_loaded_payload(&selected)
        .ok_or_else(|| "RuntimeError: installed payload identity is unavailable".to_string())?;
    if identity::freeze_loaded_payload(&selected) != Some(loaded.clone()) {
        return Err("RuntimeError: installed payload identity changed during startup".to_string());
    }
    Ok(Bootstrap {
        executable: selected,
        payload: loaded,
    })
}

/// Port of `create_server` (`serving/entrypoint.py:140`).
pub fn create_server(address: Option<(String, i64)>) -> Result<ResilientProxyServer, String> {
    let address = match address {
        Some(address) => address,
        None => (
            runtime_config::listener_host().to_string(),
            listener_port(&environment_source())
                .map_err(|error| format!("ConfigurationError: {error}"))?,
        ),
    };
    ResilientProxyServer::new(address, server_bindings(), true)
}

/// Port of `run` (`serving/entrypoint.py:149`).
pub fn run(handoff_child: bool) -> i32 {
    match bootstrap(None) {
        Ok(bootstrap) => {
            if let Ok(mut process) = PROCESS.lock() {
                *process = Some(bootstrap);
            }
        }
        Err(error) => {
            let class = error
                .split_once(": ")
                .map(|(kind, _)| kind)
                .unwrap_or(&error);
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
            log_line("event=configuration_error exception=ConfigurationError");
            return 2;
        }
    };
    if handoff_child {
        return handoff::run_child(&handoff_context());
    }
    log_line(&format!("event=listener_starting listener={host}:{port}"));
    let server = match create_server(None) {
        Ok(server) => Arc::new(server),
        Err(error) => {
            let class = error
                .split_once(": ")
                .map(|(kind, _)| kind)
                .unwrap_or(&error);
            log_line(&format!(
                "event=listener_bind_failed listener={host}:{port} exception={class}"
            ));
            return 2;
        }
    };
    handoff::serve_with_resume(&server, &handoff_context(), None);
    server.server_close();
    0
}
