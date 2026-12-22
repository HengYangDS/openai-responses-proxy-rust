//! Command-line composition boundary, ported from `cli/`.

#![forbid(unsafe_code)]

pub mod application;
pub mod commands;
pub mod help;
pub mod json;
pub mod outcome;
pub mod presentation;

use serde_json::Value;

pub use application::PUBLIC_COMMANDS;

/// Port of `next_action` (`outcome.py:70`).
pub fn next_action(command: String, evidence: Value) -> Result<Option<String>, String> {
    outcome::next_action(&command, &evidence)
}

/// Port of `render` (`presentation.py:35`).
pub fn render(command: String, result: Option<Value>) -> Result<String, String> {
    presentation::render(&command, result.as_ref())
}

/// Port of `pending_handoff_wait` (`presentation.py:172`).
pub fn pending_handoff_wait(seconds: f64) -> Result<String, String> {
    Ok(presentation::pending_handoff_wait(seconds))
}

/// Port of `error` (`presentation.py:177`).
pub fn error(message: String, next_command: String) -> Result<String, String> {
    Ok(presentation::error(&message, &next_command))
}
