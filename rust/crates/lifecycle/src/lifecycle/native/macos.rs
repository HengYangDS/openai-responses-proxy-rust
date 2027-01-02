//! macOS launchd user-agent supervision.

use std::path::{Path, PathBuf};
use std::time::Duration;

use openai_responses_proxy_rust_serving::serving::roles;

use super::super::{context, owned_files, system_tools};
use super::{ServiceAdapter, ServiceError, process};

const SERVICE_ABSENT: i32 = 113;
const SESSION_TYPES: [&str; 2] = ["Aqua", "Background"];

/// The launchd user-agent supervision adapter.
#[derive(Debug)]
pub struct LaunchdAdapter;

fn failed(message: impl ToString) -> ServiceError {
    ServiceError::Failed(message.to_string())
}

fn unavailable(message: impl ToString) -> ServiceError {
    ServiceError::Unavailable(message.to_string())
}

fn tool(name: &str) -> Result<PathBuf, ServiceError> {
    system_tools::posix_tool(name)
        .ok_or_else(|| unavailable(format!("native macOS tool is unavailable: {name}")))
}

fn run(args: &[&str], step: &str) -> Result<system_tools::ToolOutput, ServiceError> {
    let launchctl = tool("launchctl")?;
    system_tools::run_text(&launchctl, args, step).map_err(failed)
}

fn uid() -> Result<String, ServiceError> {
    process::current_uid().map_err(failed)
}

fn plist_path(ctx: &context::InstallationContext) -> PathBuf {
    Path::new(&ctx.user_home)
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{}.plist", ctx.service_id()))
}

fn service_target(domain: &str, service_id: &str) -> String {
    format!("{domain}/{service_id}")
}

fn domains(_ctx: &context::InstallationContext) -> Result<Vec<String>, ServiceError> {
    let uid = uid()?;
    let user = format!("user/{uid}");
    let printed = run(&["print", &user], "launchctl domain print")?;
    if printed.code != 0 || !printed.stdout_text().contains("\ttype = user") {
        return Err(unavailable(
            "a reachable launchd user domain is required for macOS installation",
        ));
    }
    let gui = format!("gui/{uid}");
    let gui_printed = run(&["print", &gui], "launchctl GUI domain print")?;
    if gui_printed.code == 0 {
        Ok(vec![user, gui])
    } else {
        Ok(vec![user])
    }
}

/// Return `None` when absent, otherwise the registered pid when launchd reports one.
fn service_state(
    ctx: &context::InstallationContext,
    domain: &str,
) -> Result<Option<Option<i64>>, ServiceError> {
    let target = service_target(domain, &ctx.service_id());
    let printed = run(&["print", &target], "launchctl service print")?;
    if printed.code == SERVICE_ABSENT {
        return Ok(None);
    }
    if printed.code != 0 {
        return Err(failed(format!(
            "launchctl print failed (exit {})",
            printed.code
        )));
    }
    let pid = printed.stdout_text().lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix("pid = ")
            .and_then(|value| value.trim().parse::<i64>().ok())
    });
    Ok(Some(pid))
}

fn registered(
    ctx: &context::InstallationContext,
) -> Result<Option<(String, Option<i64>)>, ServiceError> {
    let mut found = Vec::new();
    for domain in domains(ctx)? {
        if let Some(pid) = service_state(ctx, &domain)? {
            found.push((domain, pid));
        }
    }
    if found.len() > 1 {
        return Err(failed(
            "launchd watchdog is registered in both user and GUI domains",
        ));
    }
    Ok(found.into_iter().next())
}

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Serialize the minimal launchd projection for one installed runtime.
#[must_use]
pub fn render_plist(ctx: &context::RuntimeContext) -> String {
    let executable = escape_xml(&ctx.executable);
    let home = escape_xml(&ctx.user_home);
    let log = escape_xml(&format!("{}/watchdog.stderr.log", ctx.log_dir));
    let label = escape_xml(&ctx.service_id());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>EnvironmentVariables</key>\n\
\t<dict>\n\
\t\t<key>HOME</key>\n\
\t\t<string>{home}</string>\n\
\t</dict>\n\
\t<key>KeepAlive</key>\n\
\t<true/>\n\
\t<key>Label</key>\n\
\t<string>{label}</string>\n\
\t<key>LimitLoadToSessionType</key>\n\
\t<array>\n\
\t\t<string>Aqua</string>\n\
\t\t<string>Background</string>\n\
\t</array>\n\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>{executable}</string>\n\
\t\t<string>{}</string>\n\
\t</array>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
\t<key>StandardErrorPath</key>\n\
\t<string>{log}</string>\n\
\t<key>StandardOutPath</key>\n\
\t<string>/dev/null</string>\n\
\t<key>ThrottleInterval</key>\n\
\t<integer>5</integer>\n\
</dict>\n\
</plist>\n",
        roles::WATCHDOG_MODE
    )
}

fn verify_document(
    ctx: &context::InstallationContext,
    document: &serde_json::Value,
) -> Result<String, ServiceError> {
    let invalid = || failed("macOS launch-agent carrier ownership is unproved");
    let Some(map) = document.as_object() else {
        return Err(invalid());
    };
    if map.get("Label").and_then(serde_json::Value::as_str) != Some(ctx.service_id().as_str()) {
        return Err(invalid());
    }
    let arguments = map
        .get("ProgramArguments")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(invalid)?;
    if arguments.len() != 2
        || arguments[1].as_str() != Some(roles::WATCHDOG_MODE)
        || arguments[0].as_str().is_none()
    {
        return Err(invalid());
    }
    let environment = map
        .get("EnvironmentVariables")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(invalid)?;
    if environment.len() != 1
        || environment.get("HOME").and_then(serde_json::Value::as_str)
            != Some(ctx.user_home.as_str())
    {
        return Err(invalid());
    }
    let session_types = map
        .get("LimitLoadToSessionType")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(invalid)?;
    if session_types
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect::<Vec<&str>>()
        != SESSION_TYPES.to_vec()
    {
        return Err(invalid());
    }
    let executable = arguments[0].as_str().unwrap_or("");
    let path = Path::new(executable);
    if !path.is_absolute() || !path.starts_with(&ctx.install_dir) {
        return Err(invalid());
    }
    Ok(executable.to_string())
}

fn configured(ctx: &context::InstallationContext) -> Result<Option<String>, ServiceError> {
    let target = plist_path(ctx);
    match std::fs::symlink_metadata(&target) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(failed("macOS launch-agent carrier is invalid"));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(failed("macOS launch-agent carrier is unavailable")),
    }
    let plutil = tool("plutil")?;
    let path = target.to_string_lossy().into_owned();
    let converted = system_tools::run_text(
        &plutil,
        &["-convert", "json", "-o", "-", &path],
        "launch-agent carrier conversion",
    )
    .map_err(failed)?;
    if converted.code != 0 {
        return Err(failed("macOS launch-agent carrier is invalid"));
    }
    let document: serde_json::Value = serde_json::from_slice(&converted.stdout)
        .map_err(|_| failed("macOS launch-agent carrier is invalid"))?;
    verify_document(ctx, &document).map(Some)
}

fn bootout(domain: &str, service_id: &str) -> Result<(), ServiceError> {
    let target = service_target(domain, service_id);
    // An unregistered label reports a nonzero exit; the following registration
    // check is what proves whether supervision is absent.
    run(&["bootout", &target], "launchctl bootout")?;
    Ok(())
}

impl ServiceAdapter for LaunchdAdapter {
    fn install(&self, ctx: &context::RuntimeContext) -> Result<(), ServiceError> {
        let target = plist_path(ctx);
        let available = domains(ctx)?;
        let content = render_plist(ctx);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| failed("macOS launch-agent carrier is unavailable"))?;
        }
        owned_files::write_bytes(&target, content.as_bytes(), 0o600, target.parent())
            .map_err(|_| failed("macOS launch-agent carrier could not be written"))?;
        let result = (|| -> Result<(), ServiceError> {
            configured(ctx)?;
            for domain in &available {
                bootout(domain, &ctx.service_id())?;
            }
            let domain = available.last().cloned().unwrap_or_default();
            let path = target.to_string_lossy().into_owned();
            let bootstrap = run(&["bootstrap", &domain, &path], "launchctl bootstrap")?;
            if bootstrap.code != 0 {
                return Err(failed(format!(
                    "launchctl bootstrap failed (exit {})",
                    bootstrap.code
                )));
            }
            let service = service_target(&domain, &ctx.service_id());
            let kickstart = run(&["kickstart", "-p", &service], "launchctl kickstart")?;
            if kickstart.code != 0 {
                return Err(failed(format!(
                    "launchctl kickstart failed (exit {})",
                    kickstart.code
                )));
            }
            match registered(ctx)? {
                Some(_) => Ok(()),
                None => Err(failed("launchd watchdog registration is unproved")),
            }
        })();
        if result.is_err() {
            for domain in &available {
                let _ = bootout(domain, &ctx.service_id());
            }
            let _ = std::fs::remove_file(&target);
        }
        result
    }

    fn uninstall(
        &self,
        ctx: &context::InstallationContext,
        _executables: &[String],
    ) -> Result<(), ServiceError> {
        let domains = domains(ctx).unwrap_or_else(|_| Vec::new());
        for domain in &domains {
            bootout(domain, &ctx.service_id())?;
        }
        let target = plist_path(ctx);
        match std::fs::remove_file(&target) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(failed("macOS launch-agent carrier removal failed")),
        }
        if registered(ctx)?.is_some() {
            return Err(failed("launchd watchdog registration remains"));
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
        match registered(ctx)? {
            None => Ok("absent".to_string()),
            Some((_domain, Some(_pid))) => Ok("running".to_string()),
            Some((_domain, None)) => Ok("installed".to_string()),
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
        context.for_executable("/opt/install/bin/openai-responses-proxy-rust".to_string())
    }

    #[test]
    fn plist_names_the_watchdog_and_only_the_user_home() {
        let text = render_plist(&runtime());
        assert!(text.contains("<string>--internal-watchdog</string>"));
        assert!(text.contains("<key>KeepAlive</key>"));
        assert!(text.contains("<key>ThrottleInterval</key>\n\t<integer>5</integer>"));
        assert!(text.contains("<string>/home/alice</string>"));
        assert!(text.contains("watchdog.stderr.log"));
    }

    #[test]
    fn carrier_verification_rejects_a_foreign_executable() {
        let ctx = runtime();
        let document = serde_json::json!({
            "Label": ctx.service_id(),
            "ProgramArguments": ["/tmp/other", "--internal-watchdog"],
            "EnvironmentVariables": {"HOME": "/home/alice"},
            "LimitLoadToSessionType": ["Aqua", "Background"],
        });
        assert!(verify_document(&ctx, &document).is_err());
    }
}
