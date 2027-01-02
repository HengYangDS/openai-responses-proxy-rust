//! Linux systemd user-unit supervision.

use std::path::{Path, PathBuf};
use std::time::Duration;

use openai_responses_proxy_rust_serving::serving::{identity, roles};

use super::super::{context, owned_files, system_tools};
use super::{ServiceAdapter, ServiceError, process};

/// The systemd user-unit supervision adapter.
#[derive(Debug)]
pub struct SystemdAdapter;

fn failed(message: impl ToString) -> ServiceError {
    ServiceError::Failed(message.to_string())
}

fn unavailable(message: impl ToString) -> ServiceError {
    ServiceError::Unavailable(message.to_string())
}

fn unit_path(ctx: &context::InstallationContext) -> PathBuf {
    Path::new(&ctx.user_home)
        .join(".config")
        .join("systemd")
        .join("user")
        .join(format!("{}.service", ctx.service_id()))
}

fn run(arguments: &[&str], step: &str) -> Result<system_tools::ToolOutput, ServiceError> {
    let systemctl = system_tools::posix_tool("systemctl")
        .ok_or_else(|| unavailable("native systemd tool is unavailable: systemctl"))?;
    system_tools::run_text(&systemctl, arguments, step).map_err(failed)
}

fn user(arguments: &[&str], step: &str) -> Result<system_tools::ToolOutput, ServiceError> {
    let mut all = vec!["--user"];
    all.extend_from_slice(arguments);
    run(&all, step)
}

fn available() -> Result<(), ServiceError> {
    let output = user(
        &["show", "--property=SystemState", "--value"],
        "systemd user manager lookup",
    )?;
    if output.code != 0
        || !(output.stdout_text().contains("SystemState=running")
            || output.stdout_text().trim() == "running")
    {
        return Err(unavailable(
            "a running systemd user manager is required for Linux installation",
        ));
    }
    Ok(())
}

fn active(ctx: &context::InstallationContext) -> Result<bool, ServiceError> {
    let service = ctx.service_id();
    let output = user(&["is-active", &service], "systemd service state")?;
    Ok(output.code == 0 && output.stdout_text().trim() == "active")
}

/// Serialize the minimal systemd user unit for one installed runtime.
#[must_use]
pub fn render_unit(ctx: &context::RuntimeContext) -> String {
    format!(
        "[Unit]\n\
Description=OpenAI Responses Proxy Rust watchdog\n\
After=network-online.target\n\
Wants=network-online.target\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart=\"{}\" {}\n\
KillMode=control-group\n\
Restart=always\n\
RestartSec=3\n\
\n\
[Install]\n\
WantedBy=default.target\n",
        ctx.executable,
        roles::WATCHDOG_MODE
    )
}

fn configured(ctx: &context::InstallationContext) -> Result<Option<String>, ServiceError> {
    let path = unit_path(ctx);
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(failed("systemd user unit is invalid"));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(failed("systemd user unit is unavailable")),
    }
    let content = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(failed("systemd user unit is unavailable")),
    };
    let line = content
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .ok_or_else(|| failed("systemd user unit ownership is unproved"))?;
    let (executable, rest) = if let Some(rest) = line.strip_prefix('"') {
        let (executable, tail) = rest
            .split_once('"')
            .ok_or_else(|| failed("systemd user unit ownership is unproved"))?;
        (executable, tail)
    } else {
        line.split_once(' ')
            .ok_or_else(|| failed("systemd user unit ownership is unproved"))?
    };
    if rest.trim() != roles::WATCHDOG_MODE {
        return Err(failed("systemd user unit ownership is unproved"));
    }
    let path = Path::new(executable);
    let generations = Path::new(&ctx.install_dir).join("generations");
    let valid = path.is_absolute()
        && path
            .strip_prefix(&generations)
            .ok()
            .map(|relative| {
                relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<String>>()
            })
            .is_some_and(|parts| {
                parts.len() == 3
                    && identity::is_payload_generation_name_text(&parts[0])
                    && parts[1] == "bin"
                    && parts[2] == openai_responses_proxy_rust_runtime::identity::COMMAND_NAME
            });
    if !valid {
        return Err(failed("systemd user unit ownership is unproved"));
    }
    Ok(Some(executable.to_string()))
}

impl ServiceAdapter for SystemdAdapter {
    fn install(&self, ctx: &context::RuntimeContext) -> Result<(), ServiceError> {
        available()?;
        let target = unit_path(ctx);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| failed("systemd user unit directory is unavailable"))?;
        }
        owned_files::write_bytes(&target, render_unit(ctx).as_bytes(), 0o644, target.parent())
            .map_err(|_| failed("systemd user unit could not be written"))?;
        let service = ctx.service_id();
        let result = (|| -> Result<(), ServiceError> {
            configured(ctx)?;
            system_tools::require_success(
                &user(&["daemon-reload"], "systemd daemon reload")?,
                "systemd daemon reload",
            )
            .map_err(failed)?;
            system_tools::require_success(
                &user(&["enable", &service], "systemd service enable")?,
                "systemd service enable",
            )
            .map_err(failed)?;
            system_tools::require_success(
                &user(&["restart", &service], "systemd service restart")?,
                "systemd service restart",
            )
            .map_err(failed)?;
            if !active(ctx)? {
                return Err(failed("systemd user service did not become active"));
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = user(&["disable", "--now", &service], "systemd service cleanup");
            let _ = std::fs::remove_file(&target);
            let _ = user(&["daemon-reload"], "systemd daemon reload");
        }
        result
    }

    fn uninstall(
        &self,
        ctx: &context::InstallationContext,
        _executables: &[String],
    ) -> Result<(), ServiceError> {
        let service = ctx.service_id();
        let _ = user(&["disable", "--now", &service], "systemd service disable");
        let target = unit_path(ctx);
        match std::fs::remove_file(&target) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(failed("systemd user unit removal failed")),
        }
        let _ = user(&["daemon-reload"], "systemd daemon reload");
        if active(ctx)? {
            return Err(failed("systemd user service remains active"));
        }
        Ok(())
    }

    fn terminate_runtime(
        &self,
        ctx: &context::RuntimeContext,
        timeout: Duration,
    ) -> Result<usize, ServiceError> {
        process::terminate_runtime(Path::new(&ctx.executable), &roles::RUNTIME_ROLES, timeout)
            .map_err(failed)
    }

    fn configured_executable(
        &self,
        ctx: &context::InstallationContext,
    ) -> Result<Option<String>, ServiceError> {
        configured(ctx)
    }

    fn status(&self, ctx: &context::InstallationContext) -> Result<String, ServiceError> {
        if active(ctx)? {
            return Ok("running".to_string());
        }
        if unit_path(ctx).exists() {
            Ok("stopped".to_string())
        } else {
            Ok("absent".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> context::RuntimeContext {
        let context = context::InstallationContext {
            install_dir: "/opt/install".to_string(),
            command: "/home/alice/.local/bin/openai-responses-proxy-rust".to_string(),
            log_dir: "/var/log/proxy".to_string(),
            user_home: "/home/alice".to_string(),
            port: 8792,
            proxy_log_max_bytes: 4194304,
            proxy_log_backup_count: 3,
            watchdog_log_max_bytes: 524288,
            watchdog_log_backup_count: 2,
            upstream_timeout: 900.0,
            upstream_read_timeout: 240.0,
            request_body_max_bytes: 67108864,
            request_body_timeout: 30.0,
            sse_buffer_max_bytes: 67108864,
            catalog_timeout: 30.0,
            catalog_max_bytes: 8388608,
            watchdog_interval: 15.0,
            watchdog_max_backoff: 120.0,
            response_failed_compaction_budget: 524288,
            response_failed_max_stages: 3,
        };
        context.for_executable(
            "/opt/install/generations/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/bin/openai-responses-proxy-rust"
                .to_string(),
        )
    }

    #[test]
    fn unit_runs_the_watchdog_and_kills_the_control_group() {
        let text = render_unit(&runtime());
        assert!(text.contains(
            "ExecStart=\"/opt/install/generations/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/bin/openai-responses-proxy-rust\" --internal-watchdog"
        ));
        assert!(text.contains("KillMode=control-group"));
        assert!(text.contains("Restart=always"));
        assert!(text.contains("WantedBy=default.target"));
    }

    #[test]
    fn configured_executable_accepts_the_rendered_generation_unit() {
        let directory = std::env::temp_dir().join(format!(
            "orpr-unit-{}",
            crate::lifecycle::encoded::uuid_hex32()
        ));
        let ctx = context::InstallationContext {
            user_home: directory.to_string_lossy().into_owned(),
            ..runtime().context.clone()
        };
        let path = unit_path(&ctx);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        owned_files::write_bytes(
            &path,
            render_unit(&runtime()).as_bytes(),
            0o644,
            path.parent(),
        )
        .unwrap();
        assert_eq!(
            configured(&ctx).unwrap(),
            Some(runtime().executable.clone())
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn configured_executable_rejects_a_foreign_unit() {
        let directory = std::env::temp_dir().join(format!(
            "orpr-unit-{}",
            crate::lifecycle::encoded::uuid_hex32()
        ));
        let ctx = context::InstallationContext {
            user_home: directory.to_string_lossy().into_owned(),
            ..runtime().context.clone()
        };
        let path = unit_path(&ctx);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "[Service]\nExecStart=\"/tmp/other\" --internal-watchdog\n",
        )
        .unwrap();
        assert!(configured(&ctx).is_err());
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
