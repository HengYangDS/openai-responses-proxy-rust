//! Supervised listener loop run by the native user service.

use std::collections::HashMap;
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use openai_responses_proxy_rust_runtime::errors;

use serde_json::Value;

use openai_responses_proxy_rust_runtime::{bounded_log, config};
use openai_responses_proxy_rust_serving::serving::roles;

use super::{candidate, runtime_spec};

type DiagnosticSink = fn(&str);

static DIAGNOSTIC: OnceLock<DiagnosticSink> = OnceLock::new();

/// Configure the process-wide diagnostic sink once from the presentation module.
pub fn configure_diagnostics(sink: DiagnosticSink) {
    let _ = DIAGNOSTIC.set(sink);
}

fn diagnostic(line: String) {
    if let Some(sink) = DIAGNOSTIC.get() {
        sink(&line);
    }
}

fn log_line(settings: &config::Settings, line: &str) {
    let line = bounded_log::operational_line("INFO", line);
    let path = Path::new(&settings.watchdog_log.path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let incoming = line.len() as i64 + 1;
    let _ = bounded_log::rotate(
        path,
        incoming,
        settings.watchdog_log.max_bytes,
        settings.watchdog_log.backup_count,
    );
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn port_answers(port: i64) -> bool {
    let Ok(address) = format!("127.0.0.1:{port}").parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
}

fn sleep(seconds: f64) {
    std::thread::sleep(Duration::from_secs_f64(seconds.max(0.05)));
}

fn environment() -> errors::Result<(HashMap<String, String>, String, String)> {
    let executable = std::env::current_exe()
        .map_err(|_| errors::plain("running product executable is unavailable"))?;
    let carrier =
        runtime_spec::from_executable(&Value::String(executable.to_string_lossy().into_owned()))?;
    let projected = runtime_spec::environment(&carrier)?;
    let Value::Object(map) = projected else {
        return Err(errors::plain(
            "runtime configuration environment is invalid",
        ));
    };
    let source: HashMap<String, String> = map
        .into_iter()
        .filter_map(|(name, value)| value.as_str().map(|text| (name, text.to_string())))
        .collect();
    let install = source
        .get(&config::environment_key("install_dir"))
        .cloned()
        .ok_or_else(|| "runtime configuration install root is invalid".to_string())?;
    let state = source
        .get(&config::environment_key("log_dir"))
        .cloned()
        .ok_or_else(|| "runtime configuration state root is invalid".to_string())?;
    Ok((source, install, state))
}

/// Run the watchdog until the native supervisor stops it.
#[must_use]
pub fn run() -> i32 {
    let (source, install_dir, state_home) = match environment() {
        Ok(values) => values,
        Err(error) => {
            diagnostic(format!("event=watchdog_configuration_error detail={error}"));
            return 2;
        }
    };
    let settings = match config::load(&source) {
        Ok(settings) => settings,
        Err(error) => {
            diagnostic(format!("event=watchdog_configuration_error detail={error}"));
            return 2;
        }
    };
    let executable = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(_) => return 2,
    };
    let child_environment =
        candidate::native_environment(Path::new(&install_dir), Path::new(&state_home));
    run_loop(&settings, &executable, &child_environment, None)
}

fn run_loop(
    settings: &config::Settings,
    executable: &Path,
    child_environment: &[(String, String)],
    limit: Option<usize>,
) -> i32 {
    let interval = settings.watchdog_interval.get();
    let maximum = settings.watchdog_max_backoff.get().max(interval);
    let mut backoff = interval;
    let mut iterations = 0usize;
    loop {
        if limit.is_some_and(|maximum| iterations >= maximum) {
            return 0;
        }
        iterations += 1;
        if port_answers(settings.port.get()) {
            sleep(interval);
            continue;
        }
        log_line(
            settings,
            &format!(
                "event=listener_starting listener=127.0.0.1:{}",
                settings.port
            ),
        );
        let mut child = match Command::new(executable)
            .arg(roles::LISTENER_MODE)
            .env_clear()
            .envs(child_environment.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => {
                log_line(settings, "event=listener_spawn_failed");
                sleep(backoff);
                backoff = (backoff * 2.0).min(maximum);
                continue;
            }
        };
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(500)),
                Err(_) => break None,
            }
        };
        let code = status.and_then(|status| status.code()).unwrap_or(-1);
        log_line(settings, &format!("event=listener_exited status={code}"));
        if started.elapsed() >= Duration::from_secs_f64(maximum) {
            backoff = interval;
        } else {
            backoff = (backoff * 2.0).min(maximum);
        }
        sleep(backoff);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(port: i64, root: &Path) -> config::Settings {
        config::Settings {
            host: "127.0.0.1".to_string(),
            port: config::Port::new(port).unwrap(),
            proxy_log: config::LogRetention {
                path: root.join("proxy.log").to_string_lossy().into_owned(),
                max_bytes: 4096,
                backup_count: 1,
            },
            watchdog_log: config::LogRetention {
                path: root.join("watchdog.log").to_string_lossy().into_owned(),
                max_bytes: 4096,
                backup_count: 1,
            },
            upstream_timeout: config::Seconds::new(1.0).unwrap(),
            upstream_read_timeout: config::Seconds::new(1.0).unwrap(),
            request_body_max_bytes: 4096,
            request_body_timeout: config::Seconds::new(1.0).unwrap(),
            sse_buffer_max_bytes: 4096,
            catalog_timeout: config::Seconds::new(1.0).unwrap(),
            catalog_max_bytes: 4096,
            watchdog_interval: config::Seconds::new(0.05).unwrap(),
            watchdog_max_backoff: config::Seconds::new(0.05).unwrap(),
            response_failed_compaction_budget: 4096,
            response_failed_max_stages: 1,
        }
    }

    fn temp_root() -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "orpr-watchdog-{}",
            crate::lifecycle::encoded::uuid_hex32()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn script(root: &Path, marker: &Path) -> std::path::PathBuf {
        let path = root.join("child.sh");
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho run >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        path
    }

    #[test]
    fn an_unused_port_does_not_answer() {
        // Port zero never accepts a TCP connection.
        assert!(!port_answers(0));
    }

    #[test]
    fn an_answered_port_spawns_no_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port() as i64;
        let root = temp_root();
        let marker = root.join("marker");
        let child = script(&root, &marker);
        let settings = settings(port, &root);
        assert_eq!(run_loop(&settings, &child, &[], Some(1)), 0);
        assert!(!marker.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_exited_listener_is_restarted() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port() as i64;
        drop(listener);
        let root = temp_root();
        let marker = root.join("marker");
        let child = script(&root, &marker);
        let settings = settings(port, &root);
        assert_eq!(run_loop(&settings, &child, &[], Some(2)), 0);
        let logged = std::fs::read_to_string(&marker).unwrap();
        assert_eq!(logged.lines().count(), 2);
        let watchdog = std::fs::read_to_string(&settings.watchdog_log.path).unwrap();
        assert_eq!(watchdog.matches("event=listener_starting").count(), 2);
        assert_eq!(watchdog.matches("event=listener_exited").count(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
