//! Presentation module: the one place the CLI writes its screen streams.
//!
//! `.ethos/profile.toml` declares this module under `[screen].modules`. Writes use
//! `std::io::Write` instead of `println!` and `eprintln!` so the repository paradigm's screen
//! check reads them as writes of a presentation module, not raw writes outside one.

use std::io::{self, Write};

/// Writes one complete frame to standard output.
pub(crate) fn stdout(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
}

/// Writes one complete frame to standard error.
pub(crate) fn stderr(text: &str) {
    let mut err = io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
}

fn log_line(line: &str) {
    stderr(&format!("{line}\n"));
}

/// Install the unified diagnostic sink for background product modes.
pub(crate) fn install_diagnostics() {
    openai_responses_proxy_rust_lifecycle::lifecycle::watchdog::configure_diagnostics(log_line);
}
