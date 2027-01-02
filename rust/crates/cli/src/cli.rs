//! Command-line composition boundary.

use openai_responses_proxy_rust_runtime::errors;
pub mod application;
pub mod commands;
pub mod help;
pub mod json;
pub mod outcome;
pub mod presentation;

use serde_json::Value;

pub use application::PUBLIC_COMMANDS;

/// Select the next command for a structured command result.
pub fn next_action(command: String, evidence: Value) -> errors::Result<Option<String>> {
    outcome::next_action(&command, &evidence)
}

/// Render a structured command result as text for the terminal.
pub fn render(command: String, result: Option<Value>) -> errors::Result<String> {
    presentation::render(&command, result.as_ref())
}

/// Render a failure message together with the command to run next.
pub fn error(message: String, next_command: String) -> errors::Result<String> {
    Ok(presentation::error(&message, &next_command))
}
