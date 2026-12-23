//! Human-readable projections, ported from `cli/presentation.py`.

use serde_json::Value;

use openai_responses_proxy_rust_runtime::identity;

use super::json;
use super::outcome;

const LABEL_WIDTH: usize = 12;
const COLUMN_GAP: usize = 2;

fn width(value: &str) -> usize {
    value.chars().count()
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => {
            let mut out: String = first.to_uppercase().collect();
            out.extend(chars.flat_map(char::to_lowercase));
            out
        }
        None => String::new(),
    }
}

fn title_case(text: &str) -> String {
    let mut out = String::new();
    let mut new_word = true;
    for character in text.chars() {
        if character.is_alphabetic() {
            if new_word {
                out.extend(character.to_uppercase());
                new_word = false;
            } else {
                out.extend(character.to_lowercase());
            }
        } else {
            out.push(character);
            new_word = true;
        }
    }
    out
}

fn page(title: &str, rows: &[(&str, String)], next_command: Option<&str>) -> String {
    let column = rows
        .iter()
        .map(|(label, _)| width(label) + COLUMN_GAP)
        .fold(LABEL_WIDTH, usize::max);
    let mut lines = vec![
        format!("{}  {title}", identity::DISPLAY_NAME),
        "-".repeat(40),
        String::new(),
    ];
    for (label, value) in rows {
        let padding = column.saturating_sub(width(label));
        lines.push(format!("  {label}{}{value}", " ".repeat(padding)));
    }
    if let Some(next_command) = next_command {
        lines.push(String::new());
        lines.push("Next".to_string());
        lines.push(format!("  {next_command}"));
    }
    lines.join("\n")
}

fn truthy_or(value: &Value, fallback: &str) -> String {
    if json::truthy(value) {
        json::text(value)
    } else {
        fallback.to_string()
    }
}

fn format_general(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    let negative = value.is_sign_negative();
    let absolute = value.abs();
    let scientific = format!("{absolute:.5e}");
    let (mantissa, exponent_text) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent_text.parse().unwrap_or(0);
    let trimmed = mantissa.trim_end_matches('0').trim_end_matches('.');
    let sign = if negative { "-" } else { "" };
    if !(-4..6).contains(&exponent) {
        let exponent_sign = if exponent < 0 { "-" } else { "+" };
        format!("{sign}{trimmed}e{exponent_sign}{:02}", exponent.abs())
    } else {
        let decimals = (5 - exponent).max(0) as usize;
        let mut fixed = format!("{absolute:.decimals$}");
        if fixed.contains('.') {
            while fixed.ends_with('0') {
                fixed.pop();
            }
            if fixed.ends_with('.') {
                fixed.pop();
            }
        }
        format!("{sign}{fixed}")
    }
}

/// Port of `render` (`presentation.py:35`).
pub fn render(command: &str, result: Option<&Value>) -> Result<String, String> {
    let Some(result) = result else {
        return Ok(String::new());
    };
    let Some(map) = json::object(result) else {
        return Ok(String::new());
    };
    let next_command = outcome::next_action(command, result)?;
    let next = next_command.as_deref();
    if command == "status" {
        let integrity = json::get(map, "payload_integrity");
        let payload_ok = json::object(&integrity)
            .and_then(|inner| inner.get("ok"))
            .is_some_and(|value| *value == Value::Bool(true));
        let listeners = json::get(map, "listener_pids");
        let listener = match listeners.as_array() {
            Some(items) if items.len() == 1 => format!("PID {}", json::text(&items[0])),
            _ => "Unavailable".to_string(),
        };
        let command_state = json::get(map, "command");
        let command_available = json::object(&command_state)
            .and_then(|inner| inner.get("state"))
            .and_then(Value::as_str)
            == Some("owned");
        let state = truthy_or(&json::get(map, "state"), "degraded");
        let absent = state == "not_installed";
        let transaction = json::get(map, "payload_transaction");
        let transaction_label = match json::object(&transaction) {
            Some(inner) => {
                let raw = json::get_default(inner, "state", Value::String("Invalid".into()));
                title_case(&json::text(&raw).replace('_', " "))
            }
            None => "None".to_string(),
        };
        let service = capitalize(&truthy_or(&json::get(map, "service"), "Unknown"));
        let rows = vec![
            ("State", title_case(&state.replace('_', " "))),
            (
                "Detail",
                truthy_or(&json::get(map, "detail"), "Unavailable"),
            ),
            (
                "Release",
                truthy_or(&json::get(map, "release"), "Not installed"),
            ),
            (
                "Payload",
                if payload_ok {
                    "Verified".to_string()
                } else if absent {
                    "Absent".to_string()
                } else {
                    "Action required".to_string()
                },
            ),
            (
                "Command",
                if command_available {
                    "Owned".to_string()
                } else if absent {
                    "Absent".to_string()
                } else {
                    "Action required".to_string()
                },
            ),
            ("Service", service),
            (
                "Listener",
                if absent {
                    "Absent".to_string()
                } else {
                    listener
                },
            ),
            ("Transaction", transaction_label),
        ];
        return Ok(page("Status", &rows, next));
    }
    if command == "doctor" {
        let raw_checks = json::get(map, "checks");
        let checks = json::object(&raw_checks);
        let mut owned_rows: Vec<(String, String)> = Vec::new();
        if let Some(checks) = checks {
            for (name, check) in checks {
                if let Some(inner) = json::object(check) {
                    let status = inner.get("status").and_then(Value::as_str);
                    owned_rows.push((
                        capitalize(name),
                        if status == Some("passed") {
                            "Passed".to_string()
                        } else {
                            "Action required".to_string()
                        },
                    ));
                }
            }
        }
        let refs: Vec<(&str, String)> = owned_rows
            .iter()
            .map(|(label, value)| (label.as_str(), value.clone()))
            .collect();
        return Ok(page("Doctor", &refs, next));
    }
    if command == "install" {
        let raw_runtime = json::get(map, "runtime");
        let runtime = json::object(&raw_runtime);
        let release_value = json::get(map, "release");
        let release = if json::truthy(&release_value) {
            json::text(&release_value)
        } else if let Some(runtime) = runtime {
            truthy_or(
                &json::get_default(runtime, "release", Value::Null),
                "Verified release",
            )
        } else {
            "Verified release".to_string()
        };
        let state = json::text(&json::get(map, "state"));
        let title = match state.as_str() {
            "upgraded" => "Upgraded",
            "unchanged" => "Already installed",
            _ => "Installed",
        };
        return Ok(page(title, &[("Release", release)], next));
    }
    if command == "reload" {
        if json::get(map, "state") == Value::String("started".into()) {
            return Ok(page(
                "Started",
                &[(
                    "Current PID",
                    json::text(&json::get_default(
                        map,
                        "new_pid",
                        Value::String("Unknown".into()),
                    )),
                )],
                next,
            ));
        }
        return Ok(page(
            "Reloaded",
            &[
                (
                    "Previous PID",
                    json::text(&json::get_default(
                        map,
                        "old_pid",
                        Value::String("Unknown".into()),
                    )),
                ),
                (
                    "Current PID",
                    json::text(&json::get_default(
                        map,
                        "new_pid",
                        Value::String("Unknown".into()),
                    )),
                ),
            ],
            next,
        ));
    }
    if command == "rollback" {
        let state = json::get(map, "state");
        if state == Value::String("unavailable".into()) {
            return Ok(page(
                "Rollback unavailable",
                &[("State", "No verified predecessor".to_string())],
                next,
            ));
        }
        if state == Value::String("unchanged".into()) {
            return Ok(page(
                "Already selected",
                &[(
                    "Release",
                    json::text(&json::get_default(
                        map,
                        "release",
                        Value::String("Unknown".into()),
                    )),
                )],
                next,
            ));
        }
        return Ok(page(
            "Rolled back",
            &[
                (
                    "From",
                    json::text(&json::get_default(
                        map,
                        "from_release",
                        Value::String("Unknown".into()),
                    )),
                ),
                (
                    "To",
                    json::text(&json::get_default(
                        map,
                        "to_release",
                        Value::String("Unknown".into()),
                    )),
                ),
            ],
            next,
        ));
    }
    if command == "recover" {
        let state_value = json::get(map, "state");
        if state_value == Value::String("not_required".into()) {
            return Ok(page(
                "No recovery required",
                &[("State", "No pending transaction".to_string())],
                next,
            ));
        }
        let state = json::text(&json::get_default(
            map,
            "state",
            Value::String("Unknown".into()),
        ));
        return Ok(page(
            &title_case(&state.replace('_', " ")),
            &[
                (
                    "Transaction",
                    json::text(&json::get_default(
                        map,
                        "transaction_id",
                        Value::String("Unknown".into()),
                    )),
                ),
                (
                    "Release",
                    json::text(&json::get_default(
                        map,
                        "version",
                        Value::String("Unknown".into()),
                    )),
                ),
            ],
            next,
        ));
    }
    if command == "uninstall" {
        let state_value = json::get(map, "state");
        if state_value == Value::String("not_installed".into()) {
            return Ok(page(
                "Not installed",
                &[("State", "Nothing to remove".to_string())],
                next,
            ));
        }
        let state = json::text(&json::get_default(
            map,
            "state",
            Value::String("uninstalled".into()),
        ));
        return Ok(page(
            &title_case(&state.replace('_', " ")),
            &[
                (
                    "Stopped",
                    json::text(&json::get_default(map, "stopped", serde_json::json!(0))),
                ),
                (
                    "Payload",
                    if state == "purged" {
                        "Removed"
                    } else {
                        "Preserved"
                    }
                    .to_string(),
                ),
            ],
            next,
        ));
    }
    Ok(String::new())
}

/// Port of `pending_handoff_wait` (`presentation.py:172`).
pub fn pending_handoff_wait(seconds: f64) -> String {
    format!(
        "Recovery waits {} seconds for a handoff request that may still be pending.",
        format_general(seconds)
    )
}

/// Port of `error` (`presentation.py:177`).
pub fn error(message: &str, next_command: &str) -> String {
    page(
        "Action required",
        &[("Problem", message.to_string())],
        Some(next_command),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_format_matches_python_g() {
        assert_eq!(format_general(2147483648.0), "2.14748e+09");
        assert_eq!(format_general(1.0), "1");
        assert_eq!(format_general(1e6), "1e+06");
        assert_eq!(format_general(1e-7), "1e-07");
        assert_eq!(format_general(0.30000000000000004), "0.3");
        assert_eq!(format_general(-0.0), "-0");
        assert_eq!(format_general(5e-324), "4.94066e-324");
    }
}
