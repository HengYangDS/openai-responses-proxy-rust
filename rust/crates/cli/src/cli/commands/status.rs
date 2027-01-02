//! Status and doctor evidence assembly.

use openai_responses_proxy_rust_runtime::errors;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::{
    command as lifecycle_command, context, deployment, encoded, generation,
    native::{self, process},
    projection, records,
};
use openai_responses_proxy_rust_serving::serving::identity as payload_identity;

use super::super::json;
use super::{CommandError, error_detail, is_symlink, lexists, lifecycle_failure};

pub(super) fn observe_service(
    ctx: &context::InstallationContext,
    active: Option<&context::RuntimeContext>,
) -> String {
    let root = Path::new(&ctx.install_dir);
    let adapter = native::adapter();
    if active.is_none() && !lexists(root) {
        return match adapter.status(ctx) {
            Ok(state) if matches!(state.as_str(), "running" | "installed") => state,
            _ => "absent".to_string(),
        };
    }
    adapter
        .status(ctx)
        .unwrap_or_else(|_| "unknown".to_string())
}

fn runtime_identity_matches(
    runtime: &Value,
    identity: &payload_identity::LoadedPayloadIdentity,
) -> bool {
    payload_identity::runtime_payload_matches(runtime, &Value::Object(identity.identity_fields()))
        .unwrap_or(false)
        && runtime.get("accepting") == Some(&Value::Bool(true))
        && runtime.get("draining") != Some(&Value::Bool(true))
}

fn roles_listener() -> Vec<&'static str> {
    openai_responses_proxy_rust_serving::serving::roles::LISTENER_ROLES.to_vec()
}

fn rollback_status(ctx: &context::InstallationContext) -> Value {
    match load_retained_or_none(ctx) {
        Err(error) => json!({"state": "invalid", "detail": error_detail(&error)}),
        Ok(None) => json!({"state": "unavailable"}),
        Ok(Some((from_release, to_release))) => {
            json!({"state": "available", "from_release": from_release, "to_release": to_release})
        }
    }
}

pub(super) fn load_retained_or_none(
    ctx: &context::InstallationContext,
) -> errors::Result<Option<(String, String)>> {
    let selection = generation::read(ctx)?;
    let root = generation::root(ctx);
    if selection.is_none() {
        if lexists(&root) {
            return Err(encoded::install_error(
                "payload generation store exists without a durable selector",
            ));
        }
        return Ok(None);
    }
    if is_symlink(&root) || !root.is_dir() {
        return Err(encoded::install_error(
            "payload generation store is unavailable or invalid",
        ));
    }
    let selection = selection.unwrap_or(generation::Selection {
        active: String::new(),
        predecessor: None,
    });
    let mut expected = BTreeSet::from([selection.active.clone()]);
    if let Some(predecessor) = &selection.predecessor {
        expected.insert(predecessor.clone());
    }
    let entries = std::fs::read_dir(encoded::fs_path(&root))
        .map_err(|_| encoded::install_error("payload generation store is unreadable"))?;
    let mut names = BTreeSet::new();
    for entry in entries {
        let entry =
            entry.map_err(|_| encoded::install_error("payload generation store is unreadable"))?;
        if entry
            .file_type()
            .map(|kind| kind.is_symlink())
            .unwrap_or(false)
            || !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
        {
            return Err(encoded::install_error(
                "payload generation store is not closed over its selector",
            ));
        }
        names.insert(entry.file_name().to_string_lossy().into_owned());
    }
    if names != expected {
        return Err(encoded::install_error(
            "payload generation store is not closed over its selector",
        ));
    }
    let Some(predecessor_id) = selection.predecessor else {
        return Ok(None);
    };
    let active_ctx = generation::context(ctx, &selection.active)?;
    let predecessor_ctx = generation::context(ctx, &predecessor_id)?;
    let successor = payload_identity::committed_payload(Path::new(&active_ctx.executable))
        .ok_or_else(|| {
            encoded::install_error("retained rollback successor generation identity is invalid")
        })?;
    let predecessor = payload_identity::committed_payload(Path::new(&predecessor_ctx.executable))
        .ok_or_else(|| {
        encoded::install_error("retained rollback predecessor generation identity is invalid")
    })?;
    let installed = records::read_installed(ctx)?;
    let bound = installed
        .as_ref()
        .and_then(json::object)
        .is_some_and(|map| {
            map.get("transaction_id").and_then(Value::as_str) == Some(selection.active.as_str())
                && map.get("version").and_then(Value::as_str) == Some(successor.release.as_str())
                && map.get("receipt_sha256").and_then(Value::as_str)
                    == Some(successor.release_receipt_sha256.as_str())
                && map.get("command").and_then(Value::as_str) == Some(ctx.command.as_str())
        });
    if !bound {
        return Err(encoded::install_error(
            "retained rollback installed binding is invalid",
        ));
    }
    Ok(Some((successor.release, predecessor.release)))
}

pub(super) fn status_evidence(
    ctx: &context::InstallationContext,
    include_rollback: bool,
) -> Result<Value, CommandError> {
    let (active, selector_error) = match generation::selected_context(ctx) {
        Ok(value) => (value, None),
        Err(error) => (None, Some(error_detail(&error))),
    };
    let (installed, installed_error) = match records::read_installed(ctx) {
        Ok(value) => (value, None),
        Err(error) => (None, Some(error_detail(&error))),
    };
    let (integrity_ok, mut integrity_detail) = match &active {
        None => (false, generation::NO_SELECTION.to_string()),
        Some(runtime) => match projection::verify_payload_manifest(runtime) {
            Ok(value) => {
                let parts = openai_responses_proxy_rust_runtime::json_value::tuple_items(&value);
                let ok = parts
                    .and_then(|items| items.first())
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let detail = parts
                    .and_then(|items| items.get(1))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                (ok, detail)
            }
            Err(error) => (false, error_detail(&error)),
        },
    };
    let control_ctx = active.clone();
    let service = observe_service(ctx, active.as_ref());
    let observed_runtime = active.as_ref().and_then(|active_ctx| {
        payload_identity::committed_payload(Path::new(&active_ctx.executable)).and_then(
            |identity| {
                deployment::read_runtime(ctx).filter(|runtime| {
                    runtime_identity_matches(runtime, &identity)
                        && deployment::runtime_process_matches(runtime, &active_ctx.executable)
                })
            },
        )
    });
    let listeners: Vec<Value> = active
        .as_ref()
        .and_then(|selected| process::pids_for(&selected.executable, &roles_listener()).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|pid| json!(pid))
        .collect();
    let runtime = observed_runtime.unwrap_or(Value::Null);
    let installed_command = if let Some(installed_value) = &installed {
        PathBuf::from(records::require_command(installed_value).map_err(lifecycle_failure)?)
    } else {
        PathBuf::from(&ctx.command)
    };
    let command_state = if let Some(control) = &control_ctx {
        lifecycle_command::status(&installed_command, Path::new(&control.executable))
            .map_err(lifecycle_failure)?
    } else {
        lifecycle_command::status_without_payload(&installed_command).map_err(lifecycle_failure)?
    };
    let payload_transaction = records::status(ctx).map_err(lifecycle_failure)?;
    let rollback = if include_rollback {
        if payload_transaction.is_some() {
            Some(json!({
                "state": "deferred",
                "detail": "payload transaction owns rollback finalization"
            }))
        } else {
            Some(rollback_status(ctx))
        }
    } else {
        None
    };
    let install_root = Path::new(&ctx.install_dir);
    let command_absent = command_state.get("state").and_then(Value::as_str) == Some("absent");
    let absent = installed.is_none()
        && !lexists(install_root)
        && service == "absent"
        && listeners.is_empty()
        && runtime.is_null()
        && payload_transaction.is_none()
        && command_absent;
    let (lifecycle_state, detail) = if let Some(error) = selector_error {
        ("invalid", error)
    } else if let Some(error) = installed_error {
        ("invalid", error)
    } else if let Some(value) = &payload_transaction
        && value.get("state").and_then(Value::as_str) == Some("invalid")
    {
        (
            "invalid",
            value
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        )
    } else if let Some(value) = &rollback
        && value.get("state").and_then(Value::as_str) == Some("invalid")
    {
        (
            "invalid",
            value
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("selected rollback predecessor is invalid")
                .to_string(),
        )
    } else if let Some(value) = &payload_transaction {
        (
            "recovery_required",
            format!(
                "payload transaction is {}",
                value
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
            ),
        )
    } else if absent {
        integrity_detail = "not installed".to_string();
        ("not_installed", "not installed".to_string())
    } else if !integrity_ok {
        ("degraded", integrity_detail.clone())
    } else if service == "running" && !runtime.is_null() {
        ("running", "native service is serving".to_string())
    } else if matches!(service.as_str(), "absent" | "stopped" | "installed") {
        ("stopped", format!("native service is {service}"))
    } else {
        ("degraded", format!("native service is {service}"))
    };
    let release = match &installed {
        Some(value) => json!(records::require_version(value).map_err(lifecycle_failure)?),
        None => Value::Null,
    };
    let mut evidence = Map::new();
    evidence.insert("state".into(), json!(lifecycle_state));
    evidence.insert("detail".into(), json!(detail));
    evidence.insert("release".into(), release);
    evidence.insert("command".into(), command_state);
    evidence.insert(
        "payload_integrity".into(),
        json!({"ok": integrity_ok, "detail": integrity_detail}),
    );
    evidence.insert("service".into(), json!(service));
    evidence.insert("listener_pids".into(), Value::Array(listeners));
    evidence.insert("runtime".into(), runtime);
    evidence.insert(
        "payload_transaction".into(),
        payload_transaction.unwrap_or(Value::Null),
    );
    if let Some(rollback) = rollback {
        evidence.insert("rollback".into(), rollback);
    }
    Ok(Value::Object(evidence))
}
