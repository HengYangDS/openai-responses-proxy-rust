//! Supervised listener loop run by the native user service.

use std::collections::HashMap;
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use openai_responses_proxy_rust_runtime::{bounded_log, config};
use openai_responses_proxy_rust_serving::serving::roles;

use super::{candidate, runtime_spec};

fn log_line(settings: &config::Settings, line: &str) {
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

fn environment() -> Result<(HashMap<String, String>, String, String), String> {
    let executable = std::env::current_exe()
        .map_err(|_| "running product executable is unavailable".to_string())?;
    let carrier =
        runtime_spec::from_executable(&Value::String(executable.to_string_lossy().into_owned()))?;
    let projected = runtime_spec::environment(&carrier)?;
    let Value::Object(map) = projected else {
        return Err("runtime configuration environment is invalid".to_string());
    };
    let source: HashMap<String, String> = map
        .into_iter()
        .filter_map(|(name, value)| value.as_str().map(|text| (name, text.to_string())))
        .collect();
    let install = source
        .get(&config::home_env())
        .cloned()
        .ok_or_else(|| "runtime configuration install root is invalid".to_string())?;
    let state = source
        .get(&config::state_home_env())
        .cloned()
        .ok_or_else(|| "runtime configuration state root is invalid".to_string())?;
    Ok((source, install, state))
}

/// Run the watchdog until the native supervisor stops it.
pub fn run() -> i32 {
    let (source, install_dir, state_home) = match environment() {
        Ok(values) => values,
        Err(error) => {
            eprintln!("event=watchdog_configuration_error detail={error}");
            return 2;
        }
    };
    let settings = match config::load(&source) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("event=watchdog_configuration_error detail={error}");
            return 2;
        }
    };
    let executable = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(_) => return 2,
    };
    let child_environment =
        candidate::native_environment(Path::new(&install_dir), Path::new(&state_home));
    let interval = settings.watchdog_interval;
    let maximum = settings.watchdog_max_backoff.max(interval);
    let mut backoff = interval;
    loop {
        if port_answers(settings.port) {
            sleep(interval);
            continue;
        }
        log_line(
            &settings,
            &format!(
                "event=listener_starting listener=127.0.0.1:{}",
                settings.port
            ),
        );
        let mut child = match Command::new(&executable)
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
                log_line(&settings, "event=listener_spawn_failed");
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
        log_line(&settings, &format!("event=listener_exited status={code}"));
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

    #[test]
    fn an_unused_port_does_not_answer() {
        // Port zero never accepts a TCP connection.
        assert!(!port_answers(0));
    }
}
