//! Presentation module: the one place the front door writes its screen streams.
//!
//! This module is added under the Screen Surface standard (R-65); `[screen].modules` in
//! `.ethos/profile.toml` names it after the ETHOS 0.2.0-beta.18 rebind accepts that section.

use std::io::{self, Write};

/// The refusal frame when the original cannot be started, written to standard error.
pub fn original_unavailable(command: &str, error: &std::io::Error) {
    let mut err = io::stderr().lock();
    let _ = writeln!(
        err,
        "front door: cannot run the original `{command}`: {error}"
    );
}
