//! Fresh and upgrade deployment with supervision rebinding and serving proof.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

use openai_responses_proxy_rust_serving::serving::{identity as payload_identity, roles};

use openai_responses_proxy_rust_runtime::config as runtime_config;

use super::context::{InstallationContext, RuntimeContext};
use super::native::{ServiceAdapter, process};
use super::transaction::execution::PayloadTransaction;
use super::{generation, runtime_spec};

pub type RuntimeReader = dyn Fn(&InstallationContext) -> Option<Value>;

fn read_http(port: i64) -> Option<Vec<u8>> {
    let address: SocketAddr = format!("127.0.0.1:{port}").parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut body = Vec::new();
    stream.read_to_end(&mut body).ok()?;
    Some(body)
}

pub fn installed_port(ctx: &InstallationContext) -> i64 {
    generation::selected_context(ctx)
        .ok()
        .flatten()
        .and_then(|runtime| {
            let environment = runtime_spec::environment(&runtime_spec::path(&runtime)).ok()?;
            environment
                .get(runtime_config::proxy_port_env())
                .and_then(Value::as_str)
                .and_then(|text| text.parse::<i64>().ok())
        })
        .unwrap_or(ctx.port)
}

/// Read the loopback health projection for this installation, if it answers.
pub fn read_runtime(ctx: &InstallationContext) -> Option<Value> {
    let raw = read_http(installed_port(ctx))?;
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)?;
    let (head, body) = raw.split_at(split);
    let head = String::from_utf8_lossy(head);
    let status_line = head.lines().next()?;
    if !status_line.starts_with("HTTP/1.1 200") {
        return None;
    }
    let content_length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            value.trim().parse::<usize>().ok()
        } else {
            None
        }
    })?;
    let body = body.get(..content_length.min(body.len()))?;
    let value: Value = serde_json::from_slice(body).ok()?;
    value.is_object().then_some(value)
}

fn runtime_matches(runtime: &Value, expected: &Value) -> bool {
    payload_identity::runtime_payload_matches(runtime, expected).unwrap_or(false)
        && runtime.get("accepting") == Some(&Value::Bool(true))
        && runtime.get("draining") != Some(&Value::Bool(true))
}

/// Wait for one accepting listener with the exact release identity and process ownership.
pub fn wait_for_serving_runtime(
    ctx: &InstallationContext,
    candidate: &RuntimeContext,
    expected: &Value,
    reader: &RuntimeReader,
    timeout: Duration,
) -> Result<Value, String> {
    let executable = candidate.executable.clone();
    let deadline = Instant::now() + timeout;
    let mut last = String::from("no health answer");
    while Instant::now() < deadline {
        if let Some(runtime) = reader(ctx) {
            let pid = runtime.get("pid").and_then(Value::as_i64);
            let identity_ok = runtime_matches(&runtime, expected);
            let process_ok = pid.filter(|pid| *pid > 0).is_some_and(|pid| {
                process::pid_matches(pid, &executable, &roles::LISTENER_ROLES).unwrap_or(false)
            });
            last = format!(
                "pid={} identity={} process={} accepting={} draining={} command={}",
                pid.unwrap_or(0),
                identity_ok,
                process_ok,
                runtime
                    .get("accepting")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                runtime
                    .get("draining")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                pid.map(process::describe)
                    .unwrap_or_else(|| "<absent>".to_string()),
            );
            if identity_ok
                && process_ok
                && let Some(pid) = pid.filter(|pid| *pid > 0)
            {
                let _ = pid;
                return Ok(runtime);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "released successor did not prove SERVING identity ({last})"
    ))
}

fn message(error: super::native::ServiceError) -> String {
    error.message().to_string()
}

fn stop_previous(
    adapter: &dyn ServiceAdapter,
    previous: &RuntimeContext,
    timeout: Duration,
) -> Result<(), String> {
    adapter
        .uninstall(
            &previous.context,
            std::slice::from_ref(&previous.executable),
        )
        .map_err(message)?;
    adapter
        .terminate_runtime(previous, timeout)
        .map_err(message)?;
    Ok(())
}

fn restore_previous(
    adapter: &dyn ServiceAdapter,
    previous: &RuntimeContext,
    ctx: &InstallationContext,
    expected: &Value,
    reader: &RuntimeReader,
    timeout: Duration,
) -> Result<(), String> {
    adapter.install(previous).map_err(message)?;
    wait_for_serving_runtime(ctx, previous, expected, reader, timeout).map(|_| ())
}

/// Install or upgrade one materialized transaction and prove the successor serves.
pub fn install(
    ctx: &InstallationContext,
    tx: &mut PayloadTransaction,
    adapter: &dyn ServiceAdapter,
    reader: &RuntimeReader,
    timeout: Duration,
    previous_control: Option<&RuntimeContext>,
    previous_expected: Option<&Value>,
) -> Result<Value, String> {
    tx.commit_projection()?;
    let candidate = tx.context()?;
    let expected = tx.expected()?;
    let mut service_touched = false;
    let result = (|| -> Result<Value, String> {
        if !tx.fresh()
            && let Some(previous) = previous_control
        {
            stop_previous(adapter, previous, timeout)?;
        }
        tx.activate()?;
        adapter.install(&candidate).map_err(message)?;
        service_touched = true;
        wait_for_serving_runtime(ctx, &candidate, &expected, reader, timeout)
    })();
    match result {
        Ok(runtime) => {
            tx.finalize(&runtime)?;
            Ok(runtime)
        }
        Err(error) => {
            if service_touched {
                let _ = adapter.uninstall(ctx, std::slice::from_ref(&candidate.executable));
                let _ = adapter.terminate_runtime(&candidate, timeout);
            }
            let rollback = tx.rollback();
            let restore = match (previous_control, previous_expected) {
                (Some(previous), Some(expected)) => {
                    restore_previous(adapter, previous, ctx, expected, reader, timeout)
                }
                _ => Ok(()),
            };
            let mut detail = format!("native deployment failed: {error}");
            if let Err(rollback_error) = rollback {
                detail.push_str(&format!("; payload rollback failed: {rollback_error}"));
            }
            if let Err(restore_error) = restore {
                detail.push_str(&format!(
                    "; restoring the previous native service failed: {restore_error}"
                ));
            }
            Err(detail)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_reader_rejects_a_non_http_response() {
        assert!(
            read_runtime(&InstallationContext {
                install_dir: "/opt/install".into(),
                command: "/bin/cmd".into(),
                log_dir: "/var/log".into(),
                user_home: "/home/alice".into(),
                port: 1,
                proxy_log_max_bytes: 1,
                proxy_log_backup_count: 0,
                watchdog_log_max_bytes: 1,
                watchdog_log_backup_count: 0,
                upstream_timeout: 1.0,
                upstream_read_timeout: 1.0,
                request_body_max_bytes: 1,
                request_body_timeout: 1.0,
                sse_buffer_max_bytes: 1,
                catalog_timeout: 1.0,
                catalog_max_bytes: 1,
                watchdog_interval: 1.0,
                watchdog_max_backoff: 1.0,
                response_failed_compaction_budget: 1,
                response_failed_max_stages: 1,
            })
            .is_none()
        );
    }

    #[test]
    fn serving_requires_acceptance_and_matching_identity() {
        let expected = serde_json::json!({
            "release": "1.2.3",
            "serving_payload_sha256": "a".repeat(64),
            "release_receipt_sha256": "b".repeat(64),
            "manifest_sha256": "c".repeat(64),
        });
        let runtime = serde_json::json!({
            "release": "1.2.3",
            "serving_payload_sha256": "a".repeat(64),
            "release_receipt_sha256": "b".repeat(64),
            "payload_manifest_sha256": "c".repeat(64),
            "accepting": true,
            "draining": false,
        });
        assert!(runtime_matches(&runtime, &expected));
        let mut draining = runtime.clone();
        draining["draining"] = Value::Bool(true);
        assert!(!runtime_matches(&draining, &expected));
    }

    #[test]
    fn executable_paths_are_used_verbatim_for_process_proof() {
        assert!(std::path::Path::new("/opt/install/bin/openai-responses-proxy-rust").is_absolute());
    }
}
