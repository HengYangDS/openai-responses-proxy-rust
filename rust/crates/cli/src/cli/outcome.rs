//! Public command outcomes and next-action selection.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::encoded;
use openai_responses_proxy_rust_runtime::{errors, identity, json_value};

use super::json;

/// The structured result of a successful public command.
#[derive(Clone, Debug)]
pub struct Success {
    /// The command that produced this result.
    pub command: String,
    /// The machine-readable result state.
    pub state: String,
    /// The command-specific evidence fields.
    pub evidence: Map<String, Value>,
    /// The process exit code.
    pub exit_code: i32,
    /// The next command to run, when the state calls for one.
    pub next_command: Option<String>,
}

/// The structured result of a failed public command.
#[derive(Clone, Debug)]
pub struct Failure {
    /// The machine-readable failure code.
    pub code: String,
    /// The human-readable failure message.
    pub problem: String,
    /// The command the operator should run next.
    pub next_command: String,
    /// The process exit code.
    pub exit_code: i32,
}

impl Failure {
    /// Build a failure result with exit code 2.
    pub fn new(code: &str, problem: impl Into<String>, next_command: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            problem: problem.into(),
            next_command: next_command.into(),
            exit_code: 2,
        }
    }
}

/// Render a command line from the executable name and arguments.
#[must_use]
pub fn command_line(arguments: &[&str]) -> String {
    let mut parts = vec![identity::COMMAND_NAME];
    parts.extend_from_slice(arguments);
    parts.join(" ")
}

/// Select the next command for a command name and its evidence object.
pub fn next_action(command: &str, evidence: &Value) -> errors::Result<Option<String>> {
    let state = encoded::dict_get(evidence, "state")?.unwrap_or(Value::Null);
    let state_text = if json::truthy(&state) {
        json::text(&state)
    } else {
        "degraded".to_string()
    };
    if command == "status" {
        let arguments: Option<Vec<&str>> = match state_text.as_str() {
            "not_installed" => Some(vec!["install", "--help"]),
            "invalid" => Some(vec!["status", "--json"]),
            "recovery_required" => Some(vec!["recover"]),
            "stopped" => Some(vec!["reload"]),
            "degraded" => Some(vec!["doctor"]),
            _ => None,
        };
        return Ok(arguments.map(|arguments| command_line(&arguments)));
    }
    if command == "doctor" {
        let named = encoded::dict_get(evidence, "next")?.unwrap_or(Value::Null);
        return Ok(match named {
            Value::String(text) => Some(text),
            _ => None,
        });
    }
    if matches!(command, "install" | "reload" | "rollback")
        || (command == "recover" && state_text != "not_required")
    {
        return Ok(Some(command_line(&["status"])));
    }
    Ok(None)
}

fn is_state(value: Option<&Value>, allowed: &[&str]) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|state| allowed.contains(&state))
}

fn is_positive_int(value: &Value) -> bool {
    json::is_int(value) && value.as_i64().is_some_and(|number| number > 0)
}

fn is_nonnegative_int(value: &Value) -> bool {
    json::is_int(value) && value.as_i64().is_some_and(|number| number >= 0)
}

fn valid_doctor_checks(checks: &Map<String, Value>) -> bool {
    let names = [
        "installation",
        "payload",
        "service",
        "listener",
        "command",
        "transaction",
        "rollback",
    ];
    !checks.is_empty()
        && checks.keys().all(|key| names.contains(&key.as_str()))
        && checks.values().all(|check| {
            let Some(map) = json::object(check) else {
                return false;
            };
            map.len() == 2
                && matches!(
                    map.get("status").and_then(Value::as_str),
                    Some("passed" | "failed")
                )
                && map.get("detail").is_some_and(Value::is_string)
        })
}

fn rest_keys(evidence: &Map<String, Value>, allowed: &[&str]) -> BTreeSet<String> {
    evidence
        .keys()
        .filter(|key| !allowed.contains(&key.as_str()))
        .cloned()
        .collect()
}

fn validate_status(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state");
    if !is_state(
        state,
        &[
            "running",
            "degraded",
            "stopped",
            "invalid",
            "not_installed",
            "recovery_required",
        ],
    ) {
        return Err("status result is invalid".into());
    }
    let detail_ok = evidence.get("detail").is_some_and(Value::is_string);
    let release_ok = matches!(
        evidence.get("release"),
        Some(Value::Null | Value::String(_))
    );
    let integrity = evidence.get("payload_integrity").and_then(json::object);
    let integrity_ok = integrity.is_some_and(|map| {
        map.len() == 2
            && map.get("ok").is_some_and(Value::is_boolean)
            && map.get("detail").is_some_and(Value::is_string)
    });
    let command = evidence.get("command").and_then(json::object);
    let command_ok = command.is_some_and(|map| {
        map.len() == 3
            && is_state(map.get("state"), &["owned", "absent", "foreign"])
            && matches!(map.get("kind"), Some(Value::Null | Value::String(_)))
            && map
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(|path| !path.is_empty())
    });
    let service_ok = evidence.get("service").is_some_and(Value::is_string);
    let listeners_ok = evidence
        .get("listener_pids")
        .and_then(Value::as_array)
        .is_some_and(|items| items.iter().all(is_positive_int));
    let runtime_ok = matches!(
        evidence.get("runtime"),
        Some(Value::Null) | Some(Value::Object(_))
    );
    let transaction_ok = matches!(
        evidence.get("payload_transaction"),
        Some(Value::Null) | Some(Value::Object(_))
    );
    if !(detail_ok
        && release_ok
        && integrity_ok
        && command_ok
        && service_ok
        && listeners_ok
        && runtime_ok
        && transaction_ok)
    {
        return Err("status result is invalid".into());
    }
    let allowed = [
        "state",
        "detail",
        "release",
        "payload_integrity",
        "command",
        "service",
        "listener_pids",
        "runtime",
        "payload_transaction",
    ];
    let rest = rest_keys(evidence, &allowed);
    if !rest.is_empty() {
        let rollback = evidence.get("rollback").and_then(json::object);
        let rollback_ok = rest.len() == 1
            && rest.contains("rollback")
            && rollback.is_some_and(|map| {
                map.keys().all(|key| {
                    matches!(
                        key.as_str(),
                        "state" | "from_release" | "to_release" | "detail"
                    )
                }) && map.get("state").is_some_and(Value::is_string)
                    && map.values().all(Value::is_string)
            });
        if !rollback_ok {
            return Err("status result is invalid".into());
        }
    }
    Ok(state.and_then(Value::as_str).unwrap_or("").to_string())
}

fn validate_doctor(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state");
    if !is_state(
        state,
        &[
            "running",
            "degraded",
            "stopped",
            "invalid",
            "not_installed",
            "recovery_required",
        ],
    ) {
        return Err("doctor result is invalid".into());
    }
    let healthy = evidence.get("ok").and_then(Value::as_bool);
    let next = evidence.get("next");
    let next_ok = matches!(next, Some(Value::Null | Value::String(_)));
    let checks = evidence.get("checks").and_then(json::object);
    if !rest_keys(evidence, &["state", "ok", "next", "checks"]).is_empty() {
        return Err("doctor result is invalid".into());
    }
    let Some(checks) = checks else {
        return Err("doctor result is invalid".into());
    };
    let Some(healthy) = healthy else {
        return Err("doctor result is invalid".into());
    };
    if !next_ok || !valid_doctor_checks(checks) {
        return Err("doctor result is invalid".into());
    }
    let all_passed = checks.values().all(|check| {
        check
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|status| status == "passed")
    });
    if healthy != all_passed || (matches!(next, None | Some(Value::Null)) != healthy) {
        return Err("doctor result is invalid".into());
    }
    Ok(state.and_then(Value::as_str).unwrap_or("").to_string())
}

fn validate_install(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state").and_then(Value::as_str).unwrap_or("");
    if matches!(state, "installed" | "upgraded" | "unchanged")
        && evidence.len() == 2
        && evidence.get("release").is_some_and(Value::is_string)
    {
        return Ok(state.to_string());
    }
    if matches!(state, "installed" | "upgraded")
        && evidence.len() == 2
        && evidence
            .get("runtime")
            .and_then(json::object)
            .and_then(|map| map.get("release"))
            .is_some_and(Value::is_string)
    {
        return Ok(state.to_string());
    }
    Err("install result is invalid".into())
}

fn validate_reload(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state").and_then(Value::as_str).unwrap_or("");
    if state == "reloaded" {
        let old_pid = evidence.get("old_pid");
        let new_pid = evidence.get("new_pid");
        let pids_ok = old_pid.is_some_and(is_positive_int)
            && new_pid.is_some_and(is_positive_int)
            && old_pid != new_pid;
        let rest = rest_keys(evidence, &["state", "old_pid", "new_pid"]);
        let rest_ok = rest.is_empty()
            || (rest.len() == 2
                && rest.contains("transaction_id")
                && rest.contains("recovered_after_controller_failure")
                && evidence.get("transaction_id").is_some_and(Value::is_string)
                && evidence.get("recovered_after_controller_failure") == Some(&Value::Bool(true)));
        if pids_ok && rest_ok {
            return Ok(state.to_string());
        }
    }
    if state == "started"
        && evidence.len() == 2
        && evidence.get("new_pid").is_some_and(is_positive_int)
    {
        return Ok(state.to_string());
    }
    Err("reload result is invalid".into())
}

fn validate_rollback(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state").and_then(Value::as_str).unwrap_or("");
    match state {
        "unavailable"
            if evidence.len() == 2 && evidence.get("detail").is_some_and(Value::is_string) =>
        {
            Ok(state.to_string())
        }
        "unchanged"
            if evidence.len() == 2 && evidence.get("release").is_some_and(Value::is_string) =>
        {
            Ok(state.to_string())
        }
        "rolled_back" => {
            let rest = rest_keys(evidence, &["state", "from_release", "to_release"]);
            let rest_ok = rest.is_empty()
                || (rest.len() == 1
                    && rest.contains("runtime")
                    && evidence.get("runtime").is_some_and(Value::is_object));
            if rest_ok
                && evidence.get("from_release").is_some_and(Value::is_string)
                && evidence.get("to_release").is_some_and(Value::is_string)
            {
                Ok(state.to_string())
            } else {
                Err("rollback result is invalid".into())
            }
        }
        _ => Err("rollback result is invalid".into()),
    }
}

fn validate_recover(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state").and_then(Value::as_str).unwrap_or("");
    if state == "not_required" && evidence.len() == 1 {
        return Ok(state.to_string());
    }
    if matches!(state, "closed" | "rolled_back" | "finalized" | "purged") {
        let rest = rest_keys(evidence, &["state", "transaction_id", "version"]);
        let has_pair = rest.contains("stopped") && rest.contains("command_removed");
        let has_restored = rest.contains("service_restored");
        let rest_ok = rest.is_empty()
            || (rest.iter().all(|key| {
                matches!(
                    key.as_str(),
                    "stopped" | "command_removed" | "service_restored"
                )
            }) && (has_pair || has_restored)
                && rest.contains("stopped") == rest.contains("command_removed")
                && evidence.get("stopped").is_none_or(is_nonnegative_int)
                && evidence
                    .get("command_removed")
                    .is_none_or(Value::is_boolean)
                && evidence
                    .get("service_restored")
                    .is_none_or(Value::is_boolean));
        if rest_ok
            && evidence.get("transaction_id").is_some_and(Value::is_string)
            && evidence.get("version").is_some_and(Value::is_string)
        {
            return Ok(state.to_string());
        }
    }
    Err("recover result is invalid".into())
}

fn validate_uninstall(evidence: &Map<String, Value>) -> errors::Result<String> {
    let state = evidence.get("state").and_then(Value::as_str).unwrap_or("");
    let rest = rest_keys(evidence, &["state", "stopped", "command_removed"]);
    let rest_ok = rest.is_empty()
        || (rest.len() == 2
            && rest.contains("transaction_id")
            && rest.contains("version")
            && evidence.get("transaction_id").is_some_and(Value::is_string)
            && evidence.get("version").is_some_and(Value::is_string));
    if matches!(
        state,
        "not_installed" | "uninstalled" | "purged" | "closed" | "rolled_back" | "finalized"
    ) && rest_ok
        && evidence.get("stopped").is_some_and(is_nonnegative_int)
        && evidence
            .get("command_removed")
            .is_some_and(Value::is_boolean)
    {
        return Ok(state.to_string());
    }
    Err("uninstall result is invalid".into())
}

/// Validate a raw command result into a [`Success`].
pub fn admit(command: &str, raw: Option<&Value>) -> errors::Result<Success> {
    let Some(raw) = raw else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            "public command result is not an object",
        ));
    };
    let Some(map) = json::object(raw) else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            "public command result is not an object",
        ));
    };
    let evidence = map.clone();
    let is_json = json_value::is_json_object(Value::Object(evidence.clone()))?
        .as_bool()
        .unwrap_or(false);
    if !is_json {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "public command result is not a finite JSON object",
        ));
    }
    let state = match command {
        "status" => validate_status(&evidence)?,
        "doctor" => validate_doctor(&evidence)?,
        "install" => validate_install(&evidence)?,
        "reload" => validate_reload(&evidence)?,
        "rollback" => validate_rollback(&evidence)?,
        "recover" => validate_recover(&evidence)?,
        "uninstall" => validate_uninstall(&evidence)?,
        _ => return Err(errors::plain(format!("{command} result is invalid"))),
    };
    let exit_code = if command == "doctor" && evidence.get("ok") == Some(&json!(false)) {
        1
    } else {
        0
    };
    let next_command = next_action(command, &Value::Object(evidence.clone()))?;
    Ok(Success {
        command: command.to_string(),
        state,
        evidence,
        exit_code,
        next_command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recover_accepts_service_restored_and_refuses_bad_shape() {
        let good = json!({
            "state": "rolled_back",
            "transaction_id": "a".repeat(32),
            "version": "0.1.0",
            "service_restored": true,
        });
        let evidence = json::object(&good).unwrap();
        assert_eq!(validate_recover(evidence).unwrap(), "rolled_back");
        let value = json!({
            "state": "rolled_back",
            "transaction_id": "a".repeat(32),
            "version": "0.1.0",
            "service_restored": "yes",
        });
        let bad = json::object(&value).unwrap();
        assert!(validate_recover(bad).is_err());
    }

    #[test]
    fn public_command_shapes_are_admitted() {
        let install = json!({"state": "unchanged", "release": "0.1.0"});
        assert_eq!(
            validate_install(json::object(&install).unwrap()).unwrap(),
            "unchanged"
        );
        let reload = json!({"state": "reloaded", "old_pid": 7, "new_pid": 8});
        assert_eq!(
            validate_reload(json::object(&reload).unwrap()).unwrap(),
            "reloaded"
        );
        let rollback = json!({
            "state": "rolled_back",
            "from_release": "0.1.1",
            "to_release": "0.1.0",
            "runtime": {"pid": 7, "release": "0.1.0"},
        });
        assert_eq!(
            validate_rollback(json::object(&rollback).unwrap()).unwrap(),
            "rolled_back"
        );
        let uninstall = json!({"state": "purged", "stopped": 0, "command_removed": true});
        assert_eq!(
            validate_uninstall(json::object(&uninstall).unwrap()).unwrap(),
            "purged"
        );
    }
}
