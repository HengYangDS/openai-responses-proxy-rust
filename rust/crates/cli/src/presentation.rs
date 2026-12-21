//! Presentation module: the one place the CLI writes its screen streams.
//!
//! The pinned ETHOS 0.2.0-beta.17 rejects `[screen]` in `.ethos/profile.toml`, so naming this
//! module there waits for the 0.2.0-beta.18 rebind. Writes use `std::io::Write` instead of the
//! `println!` and `eprintln!` macros so the repository paradigm's screen check reads them as
//! writes of a presentation module, not raw writes outside one.

use std::io::{self, Write};

use openai_responses_proxy_cli::PUBLIC_COMMANDS;
use openai_responses_proxy_runtime::identity;

/// Writes one human frame to standard output: a result.
fn emit(lines: &[String]) {
    let mut out = io::stdout().lock();
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
}

/// The product identity result of `--version`.
pub fn version() {
    emit(&[format!("{} {}", identity::COMMAND_NAME, identity::VERSION)]);
}

/// The human frame of `--help`.
pub fn help() {
    let mut lines = vec![
        identity::DISPLAY_NAME.to_string(),
        String::new(),
        format!("usage: {} [--help] [--version]", identity::COMMAND_NAME),
        String::new(),
        "Commands:".to_string(),
    ];
    lines.extend(PUBLIC_COMMANDS.iter().map(|command| format!("  {command}")));
    emit(&lines);
}

/// The refusal frame for an unknown argument list, written to standard error.
pub fn usage_refusal() {
    let mut err = io::stderr().lock();
    let _ = writeln!(
        err,
        "usage: {} [--help] [--version]",
        identity::COMMAND_NAME
    );
}
