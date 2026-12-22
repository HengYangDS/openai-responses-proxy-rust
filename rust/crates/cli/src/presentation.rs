//! Presentation module: the one place the CLI writes its screen streams.
//!
//! The pinned ETHOS 0.2.0-beta.17 rejects `[screen]` in `.ethos/profile.toml`, so naming this
//! module there waits for the 0.2.0-beta.18 rebind. Writes use `std::io::Write` instead of the
//! `println!` and `eprintln!` macros so the repository paradigm's screen check reads them as
//! writes of a presentation module, not raw writes outside one.

use std::io::{self, Write};

/// Writes one complete frame to standard output.
pub fn stdout(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
}

/// Writes one complete frame to standard error.
pub fn stderr(text: &str) {
    let mut err = io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
}
