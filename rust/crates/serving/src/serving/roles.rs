//! Private executable roles and process identity owned by the serving domain.

use std::path::PathBuf;

use openai_responses_proxy_rust_runtime::errors;

/// The internal listener role flag.
pub const LISTENER_MODE: &str = "--internal-listener";
/// The internal watchdog role flag.
pub const WATCHDOG_MODE: &str = "--internal-watchdog";
/// The internal prewarm role flag.
pub const PREWARM_MODE: &str = "--internal-prewarm";
/// The roles that run the listener.
pub const LISTENER_ROLES: [&str; 1] = [LISTENER_MODE];
/// All internal runtime roles.
pub const RUNTIME_ROLES: [&str; 3] = [LISTENER_MODE, WATCHDOG_MODE, PREWARM_MODE];

/// The canonical path of the running executable.
pub fn current_executable() -> errors::Result<PathBuf> {
    let unavailable = || {
        errors::labelled(
            errors::RUNTIME_STATE,
            "running product executable is unavailable",
        )
    };
    let selected = std::env::current_exe().map_err(|_| unavailable())?;
    selected.canonicalize().map_err(|_| unavailable())
}
