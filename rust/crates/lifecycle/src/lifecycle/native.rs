//! Native user supervision adapters and the operations deployment depends on.

use std::time::Duration;

use super::context::{InstallationContext, RuntimeContext};

pub mod linux;
pub mod macos;
pub mod process;

#[derive(Clone, Debug)]
pub enum ServiceError {
    Unavailable(String),
    Failed(String),
}

impl ServiceError {
    pub fn message(&self) -> &str {
        match self {
            ServiceError::Unavailable(message) | ServiceError::Failed(message) => message,
        }
    }
}

/// Native supervision operations required by payload deployment.
pub trait ServiceAdapter {
    fn install(&self, ctx: &RuntimeContext) -> Result<(), ServiceError>;

    fn uninstall(
        &self,
        ctx: &InstallationContext,
        executables: &[String],
    ) -> Result<(), ServiceError>;

    fn terminate_runtime(
        &self,
        ctx: &RuntimeContext,
        timeout: Duration,
    ) -> Result<usize, ServiceError>;

    fn configured_executable(
        &self,
        ctx: &InstallationContext,
    ) -> Result<Option<String>, ServiceError>;

    fn status(&self, ctx: &InstallationContext) -> Result<String, ServiceError>;
}

/// Return the adapter for the running host, or an unavailable one elsewhere.
#[cfg(target_os = "macos")]
pub fn adapter() -> Box<dyn ServiceAdapter> {
    Box::new(macos::LaunchdAdapter)
}

/// Return the adapter for the running host, or an unavailable one elsewhere.
#[cfg(target_os = "linux")]
pub fn adapter() -> Box<dyn ServiceAdapter> {
    Box::new(linux::SystemdAdapter)
}

/// Return the adapter for the running host, or an unavailable one elsewhere.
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
