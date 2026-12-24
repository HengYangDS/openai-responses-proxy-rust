//! Private executable roles and process identity owned by the serving domain.

use std::path::PathBuf;

pub const LISTENER_MODE: &str = "--internal-listener";
pub const WATCHDOG_MODE: &str = "--internal-watchdog";
pub const PREWARM_MODE: &str = "--internal-prewarm";
pub const LISTENER_ROLES: [&str; 1] = [LISTENER_MODE];
pub const RUNTIME_ROLES: [&str; 3] = [LISTENER_MODE, WATCHDOG_MODE, PREWARM_MODE];

pub fn current_executable() -> Result<PathBuf, String> {
    let selected = std::env::current_exe()
        .map_err(|_| "RuntimeError: running product executable is unavailable".to_string())?;
    selected
        .canonicalize()
        .map_err(|_| "RuntimeError: running product executable is unavailable".to_string())
}
