//! Doctor classification, ported from `cli/application.py`.

use serde_json::{Map, Value, json};

use super::super::json;
use super::super::outcome::command_line;

pub(super) fn doctor(evidence: &Value) -> Value {
    let map = json::object(evidence).cloned().unwrap_or_default();
    let state = json::get(&map, "state");
    if state == Value::String("not_installed".into()) {
        return json!({
            "ok": false,
            "state": "not_installed",
            "next": command_line(&["install", "--help"]),
            "checks": {"installation": {"status": "failed", "detail": "not installed"}}
        });
    }
    let integrity = json::get(&map, "payload_integrity");
    let integrity_ok = json::object(&integrity)
        .and_then(|inner| inner.get("ok"))
        .is_some_and(|value| *value == Value::Bool(true));
    let service_value = json::get(&map, "service");
    let service = service_value.as_str().unwrap_or("");
    let service_detail =
        if ["running", "installed", "outdated", "absent", "unknown"].contains(&service) {
            service
        } else {
            "unknown"
        };
    let runtime = json::get(&map, "runtime");
    let listener_ok = json::object(&runtime).is_some_and(|inner| {
        inner.get("pid").is_some_and(json::is_int)
            && inner.get("accepting") != Some(&Value::Bool(false))
    });
    let command_value = json::get(&map, "command");
    let command_state = json::object(&command_value)
        .and_then(|inner| inner.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let command_ok = command_state == "owned";
    let transaction_state = json::get(&map, "payload_transaction");
    let transaction_ok = transaction_state.is_null();
    let transaction_detail = if let Some(inner) = json::object(&transaction_state) {
        match inner.get("state").and_then(Value::as_str) {
            Some(value)
                if [
                    "prepared",
                    "materialized",
                    "activated",
                    "recovery_required",
                    "closed",
                    "rolled_back",
                    "finalized",
                    "purged",
                    "invalid",
                ]
                .contains(&value) =>
            {
                value
            }
            _ => "invalid",
        }
    } else {
        "invalid"
    };
    let rollback_value = json::get(&map, "rollback");
    let rollback_state = json::object(&rollback_value)
        .and_then(|inner| inner.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("unavailable");
    let rollback_detail =
        if ["available", "unavailable", "deferred", "invalid"].contains(&rollback_state) {
            rollback_state
        } else {
            "invalid"
        };
    let rollback_ok = rollback_detail != "invalid";
    let mut checks = Map::new();
    let mut add = |name: &str, passed: bool, detail: &str| {
        checks.insert(
            name.to_string(),
            json!({"status": if passed {"passed"} else {"failed"}, "detail": detail}),
        );
    };
    add(
        "payload",
        integrity_ok,
        if integrity_ok {
            "verified"
        } else {
            "unavailable or invalid"
        },
    );
    add("service", service == "running", service_detail);
    add(
        "listener",
        listener_ok,
        if listener_ok {
            "accepting"
        } else {
            "unavailable or identity mismatch"
        },
    );
    add(
        "command",
        command_ok,
        if command_ok {
            "owned"
        } else {
            "absent or foreign"
        },
    );
    add(
        "transaction",
        transaction_ok,
        if transaction_ok {
            "none"
        } else {
            transaction_detail
        },
    );
    add("rollback", rollback_ok, rollback_detail);
    let mut checks_passed = checks
        .values()
        .all(|check| check.get("status").and_then(Value::as_str) == Some("passed"));
    let state_text = state.as_str().unwrap_or("");
    if state_text != "running" && checks_passed {
        let detail = if ["degraded", "invalid", "recovery_required"].contains(&state_text) {
            state_text
        } else {
            "invalid"
        };
        checks.insert(
            "installation".into(),
            json!({"status": "failed", "detail": detail}),
        );
        checks_passed = false;
    }
    let install_restores = integrity_ok
        && ["owned", "absent"].contains(&command_state)
        && ["absent", "installed"].contains(&service_detail)
        && (command_state == "absent" || service_detail == "absent")
        && (listener_ok
            || json::get(&map, "listener_pids")
                .as_array()
                .is_some_and(Vec::is_empty));
    let next_command = if state_text == "invalid" {
        Some(command_line(&["status", "--json"]))
    } else if state_text == "recovery_required" {
        Some(command_line(&["recover"]))
    } else if state_text == "stopped" {
        Some(command_line(&["reload"]))
    } else if install_restores {
        Some(command_line(&["install", "--help"]))
    } else if listener_ok && command_ok && ["installed", "outdated"].contains(&service_detail) {
        Some(command_line(&["reload"]))
    } else if !checks_passed {
        Some(command_line(&["status", "--json"]))
    } else {
        None
    };
    let report_state = match state_text {
        "recovery_required" => "recovery_required",
        "stopped" => "stopped",
        "running" | "degraded" if checks_passed => "running",
        "running" | "degraded" => "degraded",
        _ => "invalid",
    };
    json!({
        "ok": checks_passed,
        "state": report_state,
        "next": next_command,
        "checks": Value::Object(checks)
    })
}
