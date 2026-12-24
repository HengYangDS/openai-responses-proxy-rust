//! Command-line composition boundary.

#![forbid(unsafe_code)]

pub mod application;
pub mod commands;
pub mod help;
pub mod json;
pub mod outcome;
pub mod presentation;

use serde_json::Value;

pub use application::PUBLIC_COMMANDS;

pub fn next_action(command: String, evidence: Value) -> Result<Option<String>, String> {
    outcome::next_action(&command, &evidence)
}

pub fn render(command: String, result: Option<Value>) -> Result<String, String> {
    presentation::render(&command, result.as_ref())
}

pub fn pending_handoff_wait(seconds: f64) -> Result<String, String> {
    Ok(presentation::pending_handoff_wait(seconds))
}

pub fn error(message: String, next_command: String) -> Result<String, String> {
    Ok(presentation::error(&message, &next_command))
}
