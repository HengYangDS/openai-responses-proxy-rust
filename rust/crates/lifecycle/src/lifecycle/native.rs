//! Native user supervision adapters and the operations deployment depends on.

use std::time::Duration;

use super::context::{InstallationContext, RuntimeContext};

pub mod linux;
pub mod macos;
pub mod process;

/// A native supervision adapter failure.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ServiceError {
    /// The adapter or a required tool is unavailable.
    Unavailable(String),
    /// A supervision operation failed.
    Failed(String),
}

impl ServiceError {
    /// The failure message text.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            ServiceError::Unavailable(message) | ServiceError::Failed(message) => message,
        }
    }
}

/// Native supervision operations required by payload deployment.
pub trait ServiceAdapter {
    /// Install and start the user service for the runtime.
    fn install(&self, ctx: &RuntimeContext) -> Result<(), ServiceError>;

    /// Remove the installed user service; both adapters currently ignore `executables`.
    fn uninstall(
        &self,
        ctx: &InstallationContext,
        executables: &[String],
    ) -> Result<(), ServiceError>;

    /// Stop runtime processes for the generation within `timeout`; returns the number signalled.
    fn terminate_runtime(
        &self,
        ctx: &RuntimeContext,
        timeout: Duration,
    ) -> Result<usize, ServiceError>;

    /// The executable path configured in the installed service; `None` when no service is installed, and an error when the carrier is unreadable or foreign.
    fn configured_executable(
        &self,
        ctx: &InstallationContext,
    ) -> Result<Option<String>, ServiceError>;

    /// The native service status text.
    fn status(&self, ctx: &InstallationContext) -> Result<String, ServiceError>;
}

/// Return the adapter for the running host.
#[cfg(target_os = "macos")]
#[must_use]
pub fn adapter() -> Box<dyn ServiceAdapter> {
    Box::new(macos::LaunchdAdapter)
}

/// Return the adapter for the running host.
#[cfg(target_os = "linux")]
pub fn adapter() -> Box<dyn ServiceAdapter> {
    Box::new(linux::SystemdAdapter)
}

/// Return the adapter for the running host.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn adapter() -> Box<dyn ServiceAdapter> {
    Box::new(UnsupportedAdapter)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
struct UnsupportedAdapter;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl ServiceAdapter for UnsupportedAdapter {
    fn install(&self, _ctx: &RuntimeContext) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable(
            "native installation is supported only on macos-arm64 and linux-x86_64".to_string(),
        ))
    }

    fn uninstall(
        &self,
        _ctx: &InstallationContext,
        _executables: &[String],
    ) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable(
            "native supervision is unavailable on this platform".to_string(),
        ))
    }

    fn terminate_runtime(
        &self,
        _ctx: &RuntimeContext,
        _timeout: Duration,
    ) -> Result<usize, ServiceError> {
        Ok(0)
    }

    fn configured_executable(
        &self,
        _ctx: &InstallationContext,
    ) -> Result<Option<String>, ServiceError> {
        Ok(None)
    }

    fn status(&self, _ctx: &InstallationContext) -> Result<String, ServiceError> {
        Ok("unknown".to_string())
    }
}
