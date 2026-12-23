//! Semantic command owners for the CLI, delegating to the lifecycle port.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::{
    command as lifecycle_command, context, generation, py, records,
};
use openai_responses_proxy_rust_runtime::{config, identity};

use super::application::Options;
use super::outcome::command_line;

mod doctor;
mod status;

#[derive(Clone, Debug)]
pub struct CommandError {
    pub code: String,
    pub message: String,
    pub next_command: String,
}

impl CommandError {
    fn new(code: &str, message: impl Into<String>, next_command: String) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            next_command,
        }
    }

    fn lifecycle(message: impl Into<String>) -> Self {
        Self::new("lifecycle_error", message, command_line(&["doctor"]))
    }

    fn install_input(message: impl Into<String>) -> Self {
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

    fn recovery_required(message: impl Into<String>) -> Self {
        Self::new("recovery_required", message, command_line(&["recover"]))
    }

    fn recovery_state(message: impl Into<String>) -> Self {
        Self::new(
            "recovery_state_invalid",
            message,
            command_line(&["status", "--json"]),
        )
    }

    fn rollback_state(message: impl Into<String>) -> Self {
        Self::new(
            "rollback_state_invalid",
            message,
            command_line(&["status", "--json"]),
        )
    }
}

fn error_detail(error: &str) -> String {
    error
        .strip_prefix("openai_responses_proxy_rust.errors.InstallError: ")
        .unwrap_or(error)
        .to_string()
}

fn lifecycle_failure(error: String) -> CommandError {
    CommandError::lifecycle(error_detail(&error))
}

fn lexists(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path)).is_ok()
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(py::fs_path(path))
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
    std::fs::create_dir_all(py::fs_path(directory))
        .map_err(|_| CommandError::lifecycle("lifecycle mutation lock is unavailable"))?;
    let path = directory.join("lifecycle.lock");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(py::fs_path(&path))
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

fn install_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let _ = ctx;
    let asset = options.asset.as_deref().unwrap_or("");
    if !Path::new(asset).is_file() {
        return Err(CommandError::install_input(
            "native release archive is unavailable",
        ));
    }
    let trust_anchor = options.trust_anchor.as_deref().unwrap_or("");
    if !Path::new(trust_anchor).is_file() {
        return Err(CommandError::install_input(
            "release trust anchor is unavailable",
        ));
    }
    Err(CommandError::lifecycle(
        "native release installation is not available",
    ))
}

fn reload_command(ctx: &context::InstallationContext) -> Result<Value, CommandError> {
    let installed = records::read_installed(ctx).map_err(lifecycle_failure)?;
    let install_root = Path::new(&ctx.install_dir);
    if installed.is_none() && !lexists(install_root) {
        return Err(CommandError::not_installed());
    }
    if records::status(ctx).map_err(lifecycle_failure)?.is_some() {
        return Err(CommandError::recovery_required(
            "complete payload recovery before reloading",
        ));
    }
    Err(CommandError::lifecycle(
        "installed runtime is not healthy enough to reload",
    ))
}

fn recover_command(ctx: &context::InstallationContext) -> Result<Value, CommandError> {
    if records::status(ctx).map_err(lifecycle_failure)?.is_none() {
        records::remove_stale_journal_temporaries(ctx).map_err(lifecycle_failure)?;
        return Ok(json!({"state": "not_required"}));
    }
    Err(CommandError::lifecycle(
        "payload transaction recovery is not available",
    ))
}

fn rollback_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let to_release = options.to_release.as_deref().unwrap_or("");
    records::version_key(to_release)
        .map_err(|_| CommandError::rollback_state("requested rollback release is invalid"))?;
    if records::status(ctx).map_err(lifecycle_failure)?.is_some() {
        return Err(CommandError::recovery_required(
            "complete payload recovery before rollback",
        ));
    }
    let installed = records::read_installed(ctx)
        .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
    if let Some(installed) = &installed {
        let installed_version = records::require_version(installed)
            .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
        if installed_version == to_release {
            return Ok(json!({"state": "unchanged", "release": to_release}));
        }
    }
    let retained = status::load_retained_or_none(ctx)
        .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
    let Some((_from, to)) = retained else {
        return Ok(
            json!({"state": "unavailable", "detail": "no verified predecessor is retained"}),
        );
    };
    if to != to_release {
        return Err(CommandError::rollback_state(format!(
            "requested release {to_release} is not the verified predecessor"
        )));
    }
    Err(CommandError::lifecycle("rollback apply is not available"))
}

fn uninstall_command(ctx: &context::InstallationContext) -> Result<Value, CommandError> {
    let pending = records::status(ctx).map_err(lifecycle_failure)?;
    if let Some(value) = &pending {
        if value.get("state").and_then(Value::as_str) == Some("invalid") {
            return Err(CommandError::recovery_state(
                "payload transaction evidence is invalid; preserve it for diagnosis",
            ));
        }
        return Err(CommandError::recovery_required(
            "complete payload recovery before uninstalling",
        ));
    }
    let installed = records::read_installed(ctx).map_err(lifecycle_failure)?;
    let command_path = if let Some(value) = &installed {
        PathBuf::from(records::require_command(value).map_err(lifecycle_failure)?)
    } else {
        PathBuf::from(&ctx.command)
    };
    let control_ctx = generation::control_context(ctx).map_err(lifecycle_failure)?;
    let command_state = if let Some(control) = &control_ctx {
        lifecycle_command::status(&command_path, Path::new(&control.executable))
            .map_err(lifecycle_failure)?
    } else {
        lifecycle_command::status_without_payload(&command_path).map_err(lifecycle_failure)?
    };
    let service_state = status::observe_service(ctx, None);
    let install_root = Path::new(&ctx.install_dir);
    let absent = installed.is_none()
        && !lexists(install_root)
        && service_state == "absent"
        && command_state.get("state").and_then(Value::as_str) == Some("absent");
    if absent {
        return Ok(json!({"state": "not_installed", "stopped": 0, "command_removed": false}));
    }
    Err(CommandError::lifecycle(
        "uninstall requires the native supervision adapter",
    ))
}

pub fn dispatch(command: &str, options: &Options) -> Result<Value, CommandError> {
    let ctx = context_for(options.port)?;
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
        "install" => install_command(&ctx, options),
        "uninstall" => uninstall_command(&ctx),
        "recover" => recover_command(&ctx),
        "reload" => reload_command(&ctx),
        "rollback" => rollback_command(&ctx, options),
        _ => Err(CommandError::lifecycle(format!(
            "{command} is not implemented"
        ))),
    }
}
