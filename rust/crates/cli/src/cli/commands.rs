//! Semantic command owners for the CLI, delegating to the lifecycle port.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use serde_json::Value;

use openai_responses_proxy_rust_lifecycle::lifecycle::{
    context, deployment, encoded, native, records,
};
use openai_responses_proxy_rust_runtime::{config, errors, identity};
use openai_responses_proxy_rust_serving::serving::identity as payload_identity;

use super::application::Options;
use super::outcome::command_line;

mod doctor;
mod install;
mod lifecycle;
mod status;

/// A failure reported by a public command dispatch.
#[derive(Clone, Debug)]
pub struct CommandError {
    /// The machine-readable failure code.
    pub code: String,
    /// The human-readable failure message.
    pub message: String,
    /// The command the operator should run next.
    pub next_command: String,
}

impl CommandError {
    fn new(code: &str, message: impl ToString, next_command: String) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            next_command,
        }
    }

    fn lifecycle(message: impl ToString) -> Self {
        Self::new("lifecycle_error", message, command_line(&["doctor"]))
    }

    fn install_input(message: impl ToString) -> Self {
        Self::new(
            "install_input_invalid",
            message,
            command_line(&["install", "--help"]),
        )
    }

    fn not_installed() -> Self {
        Self::new(
            "not_installed",
            format!("{} is not installed", identity::DISPLAY_NAME),
            command_line(&["install", "--help"]),
        )
    }

    fn recovery_required(message: impl ToString) -> Self {
        Self::new("recovery_required", message, command_line(&["recover"]))
    }

    fn recovery_state(message: impl ToString) -> Self {
        Self::new(
            "recovery_state_invalid",
            message,
            command_line(&["status", "--json"]),
        )
    }

    fn rollback_state(message: impl ToString) -> Self {
        Self::new(
            "rollback_state_invalid",
            message,
            command_line(&["status", "--json"]),
        )
    }
}

fn error_detail(error: &errors::ProductError) -> String {
    error
        .message_of(errors::INSTALL)
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string())
}

fn lifecycle_failure(error: errors::ProductError) -> CommandError {
    CommandError::lifecycle(error_detail(&error))
}

fn lexists(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path)).is_ok()
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(encoded::fs_path(path))
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

fn context_for(port: i64) -> Result<context::InstallationContext, CommandError> {
    context::InstallationContext::create(
        port,
        config::DEFAULT_PROXY_LOG_MAX_BYTES,
        config::DEFAULT_PROXY_LOG_BACKUP_COUNT,
        config::DEFAULT_WATCHDOG_LOG_MAX_BYTES,
        config::DEFAULT_WATCHDOG_LOG_BACKUP_COUNT,
    )
    .map_err(lifecycle_failure)
}

struct LifecycleLock {
    file: File,
}

impl Drop for LifecycleLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn acquire_lock(ctx: &context::InstallationContext) -> Result<LifecycleLock, CommandError> {
    let directory = Path::new(&ctx.log_dir);
    std::fs::create_dir_all(encoded::fs_path(directory))
        .map_err(|_| CommandError::lifecycle("lifecycle mutation lock is unavailable"))?;
    let path = directory.join("lifecycle.lock");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(encoded::fs_path(&path))
        .map_err(|_| CommandError::lifecycle("lifecycle mutation lock is unavailable"))?;
    match file.try_lock() {
        Ok(()) => Ok(LifecycleLock { file }),
        Err(TryLockError::WouldBlock) => Err(CommandError::lifecycle(
            "lifecycle mutation is already in progress",
        )),
        Err(TryLockError::Error(_)) => Err(CommandError::lifecycle(
            "lifecycle mutation lock is unavailable",
        )),
    }
}

fn service_failure(error: native::ServiceError) -> CommandError {
    CommandError::lifecycle(error.message().to_string())
}

fn expected_identity(identity: &payload_identity::LoadedPayloadIdentity) -> Value {
    Value::Object(identity.identity_fields())
}

fn runtime_matches_identity(
    runtime: Option<&Value>,
    identity: &payload_identity::LoadedPayloadIdentity,
) -> bool {
    let Some(runtime) = runtime else {
        return false;
    };
    let expected = expected_identity(identity);
    payload_identity::runtime_payload_matches(runtime, &expected).unwrap_or(false)
        && runtime.get("accepting") == Some(&Value::Bool(true))
        && runtime.get("draining") != Some(&Value::Bool(true))
}

fn command_path_for(
    ctx: &context::InstallationContext,
    installed: Option<&Value>,
) -> Result<PathBuf, CommandError> {
    match installed {
        Some(value) => Ok(PathBuf::from(
            records::require_command(value).map_err(lifecycle_failure)?,
        )),
        None => Ok(PathBuf::from(&ctx.command)),
    }
}

/// Run one public command with the parsed options.
pub fn dispatch(command: &str, options: &Options) -> Result<Value, CommandError> {
    let mut ctx = context_for(options.port)?;
    if command != "install" || !options.port_explicit {
        ctx.port = deployment::installed_port(&ctx);
    }
    let _lock = if matches!(
        command,
        "install" | "uninstall" | "recover" | "reload" | "rollback"
    ) {
        Some(acquire_lock(&ctx)?)
    } else {
        None
    };
    match command {
        "status" => status::status_evidence(&ctx, true),
        "doctor" => Ok(doctor::doctor(&status::status_evidence(&ctx, true)?)),
        "install" => install::install_command(&ctx, options),
        "uninstall" => lifecycle::uninstall_command(&ctx, options),
        "recover" => lifecycle::recover_command(&ctx, options),
        "reload" => lifecycle::reload_command(&ctx, options),
        "rollback" => lifecycle::rollback_command(&ctx, options),
        _ => Err(CommandError::lifecycle(format!(
            "{command} is not implemented"
        ))),
    }
}
