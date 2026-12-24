//! Process and loopback health capabilities for protocol-v2 handoff.

use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

use openai_responses_proxy_rust_runtime::config as runtime_config;
use openai_responses_proxy_rust_runtime::identity;

use super::super::super::identity::value_eq;
use super::{
    ChildProcessContext, HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS, HANDOFF_CONTROL_MAX_BYTES,
    HANDOFF_PROTOCOL_VERSION, HandoffChild, JsonObject, Listener, decode_control_message,
    encode_control_message, error, read_limited_line,
};

fn is_runtime_state(name: &str) -> bool {
    let product = format!("{}_", identity::ENVIRONMENT_PREFIX);
    name.starts_with(&product)
        || name.starts_with("PYTHON")
        || name.starts_with("PYINSTALLER_")
        || name.starts_with("_PYI_")
}

fn native_process_environment(
    install_root: &std::path::Path,
    state_root: &std::path::Path,
) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = std::env::vars()
        .filter(|(name, _)| name != "PATH" && !is_runtime_state(name))
        .collect();
    let absolute = |path: &std::path::Path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    };
    environment.retain(|(name, _)| {
        name != "OPENAI_RESPONSES_PROXY_RUST_HOME"
            && name != "OPENAI_RESPONSES_PROXY_RUST_STATE_HOME"
    });
    environment.push((
        format!("{}_HOME", identity::ENVIRONMENT_PREFIX),
        absolute(install_root).to_string_lossy().into_owned(),
    ));
    environment.push((
        format!("{}_STATE_HOME", identity::ENVIRONMENT_PREFIX),
        absolute(state_root).to_string_lossy().into_owned(),
    ));
    environment.push((
        "PATH".to_string(),
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string()),
    ));
    environment.push(("PYINSTALLER_RESET_ENVIRONMENT".to_string(), "1".to_string()));
    environment
}

pub fn spawn_child(
    listener: Option<&std::net::TcpListener>,
    expected: &JsonObject,
    context: &dyn ChildProcessContext,
    startup_timeout_seconds: f64,
) -> Result<HandoffChild, String> {
    use std::os::fd::AsRawFd;
    let listener_fd = listener.map(AsRawFd::as_raw_fd).unwrap_or(-1);
    let executable = context.executable();
    let install_root = executable
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(&executable);
    let environment = native_process_environment(install_root, &context.state_root());
    let process = context
        .spawn_process(&executable, &["--internal-handoff-child"], &environment)
        .map_err(|_| error("handoff child could not be started"))?;
    let mut child = HandoffChild::new(process)?;
    let mut message = JsonObject::new();
    message.insert("type".to_string(), Value::String("prepare".to_string()));
    message.insert(
        "protocol_version".to_string(),
        Value::from(HANDOFF_PROTOCOL_VERSION),
    );
    for key in [
        "transaction_id",
        "release",
        "serving_payload_sha256",
        "release_receipt_sha256",
        "manifest_sha256",
    ] {
        if let Some(value) = expected.get(key) {
            message.insert(key.to_string(), value.clone());
        }
    }
    let prepared = (|| -> Result<(), String> {
        child.await_runtime(startup_timeout_seconds)?;
        message.insert("listener_fd".to_string(), Value::from(listener_fd));
        child.send_message(&message)
    })();
    if let Err(failure) = prepared {
        if !child
            .terminate_bounded(HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS)
            .unwrap_or(false)
        {
            let _ = child.kill_bounded(HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS);
        }
        return Err(failure);
    }
    Ok(child)
}

pub fn listener_from_prepare(message: &JsonObject) -> Result<Listener, String> {
    let listener_fd = match message.get("listener_fd") {
        Some(Value::Number(n)) if !n.is_f64() => n.as_i64(),
        _ => None,
    };
    let Some(fd) = listener_fd.filter(|fd| *fd >= 0) else {
        return Err(error("invalid inherited listener fd"));
    };
    let fd = i32::try_from(fd).map_err(|_| error("invalid inherited listener fd"))?;
    Ok(Listener::Inherited { fd })
}

fn read_health(port: i64, timeout_seconds: f64) -> Result<JsonObject, String> {
    let url = runtime_config::loopback_url(port, "/healthz");
    let timeout = Duration::from_secs_f64(timeout_seconds.max(0.1));
    let address = SocketAddr::from((
        [127, 0, 0, 1],
        u16::try_from(port).map_err(|_| error("handoff health port is invalid"))?,
    ));
    let mut stream = TcpStream::connect_timeout(&address, timeout)
        .map_err(|_| error("handoff health request failed"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let host = url.split('/').nth(2).unwrap_or("127.0.0.1");
    let request = format!("GET /healthz HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|_| error("handoff health request failed"))?;
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = stream
            .read(&mut buffer)
            .map_err(|_| error("handoff health request failed"))?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..read]);
        if raw.len() > HANDOFF_CONTROL_MAX_BYTES + 4096 {
            return Err(error("handoff health response exceeds the control limit"));
        }
    }
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| error("handoff health response is invalid"))?;
    let payload = &raw[split + 4..];
    if payload.len() > HANDOFF_CONTROL_MAX_BYTES {
        return Err(error("handoff health response exceeds the control limit"));
    }
    let text =
        std::str::from_utf8(payload).map_err(|_| error("handoff health response is invalid"))?;
    let value: Value =
        serde_json::from_str(text).map_err(|_| error("handoff health response is invalid"))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(error("handoff health response must be an object")),
    }
}

pub fn probe_health(
    port: i64,
    timeout_seconds: f64,
    expected: Option<&JsonObject>,
) -> Result<JsonObject, String> {
    let Some(expected) = expected else {
        return read_health(port, timeout_seconds);
    };
    let deadline = Instant::now() + Duration::from_secs_f64(timeout_seconds.max(0.1));
    loop {
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_secs_f64();
        if remaining <= 0.0 {
            return Err(error("handoff child health identity did not converge"));
        }
        let health = read_health(port, remaining.min(1.0)).ok();
        if let Some(health) = health {
            let matches = expected.iter().all(|(field, value)| {
                health
                    .get(field)
                    .is_some_and(|other| value_eq(other, value))
            });
            if matches {
                return Ok(health);
            }
        }
        std::thread::sleep(Duration::from_secs_f64(remaining.min(0.05)));
    }
}

pub fn read_control_message<R: BufRead + ?Sized>(stream: &mut R) -> Result<JsonObject, String> {
    let line = read_limited_line(stream, HANDOFF_CONTROL_MAX_BYTES + 1)?;
    decode_control_message(
        &line,
        "EOFError: handoff control pipe closed",
        "handoff control message exceeds the limit",
        "handoff control message is invalid",
        "handoff control message must be an object",
    )
}

pub fn write_control_message<W: Write + ?Sized>(
    stream: &mut W,
    message: &JsonObject,
) -> Result<(), String> {
    let encoded = encode_control_message(message, "handoff control message exceeds the limit")?;
    stream
        .write_all(&encoded)
        .and_then(|()| stream.flush())
        .map_err(|_| error("handoff control pipe write failed"))
}
