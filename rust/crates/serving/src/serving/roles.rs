//! Private executable roles and process identity owned by the serving domain, ported from `serving/roles.py`.

use std::path::PathBuf;

pub const LISTENER_MODE: &str = "--internal-listener";
pub const WATCHDOG_MODE: &str = "--internal-watchdog";
pub const HANDOFF_CHILD_MODE: &str = "--internal-handoff-child";
pub const PREWARM_MODE: &str = "--internal-prewarm";
pub const LISTENER_ROLES: [&str; 2] = [LISTENER_MODE, HANDOFF_CHILD_MODE];
pub const RUNTIME_ROLES: [&str; 4] = [
    LISTENER_MODE,
    HANDOFF_CHILD_MODE,
    WATCHDOG_MODE,
    PREWARM_MODE,
];

/// Port of `current_executable` (`serving/roles.py:19`).
pub fn current_executable() -> Result<PathBuf, String> {
    let selected = std::env::current_exe()
        .map_err(|_| "RuntimeError: running product executable is unavailable".to_string())?;
    selected
        .canonicalize()
        .map_err(|_| "RuntimeError: running product executable is unavailable".to_string())
}
