//! Command-line composition boundary.

#![forbid(unsafe_code)]

use openai_responses_proxy_rust_runtime::errors;
pub mod application;
pub mod commands;
pub mod help;
pub mod json;
pub mod outcome;
pub mod presentation;

use serde_json::Value;

pub use application::PUBLIC_COMMANDS;

pub fn next_action(command: String, evidence: Value) -> errors::Result<Option<String>> {
    outcome::next_action(&command, &evidence)
}

pub fn render(command: String, result: Option<Value>) -> errors::Result<String> {
    presentation::render(&command, result.as_ref())
}

pub fn error(message: String, next_command: String) -> errors::Result<String> {
    Ok(presentation::error(&message, &next_command))
}
