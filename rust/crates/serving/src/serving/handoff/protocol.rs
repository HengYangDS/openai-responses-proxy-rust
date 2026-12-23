//! Bounded wire and process capabilities for protocol-v2 listener handoff, ported from
//! `serving/handoff/protocol.py`.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use openai_responses_proxy_rust_relay::protocol::protocol::pyencode::py_float_repr;

pub type JsonObject = Map<String, Value>;

pub const HANDOFF_PROTOCOL_VERSION: i64 = 2;
pub const HANDOFF_CONTROL_MAX_BYTES: usize = 32 * 1024;
pub const HANDOFF_CONTROL_RECEIVE_TIMEOUT_SECONDS: f64 = 5.0;
pub const HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS: f64 = 5.0;
pub const HANDOFF_STARTUP_TIMEOUT_SECONDS: f64 = 30.0;
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

pub fn error(message: &str) -> String {
    format!("openai_responses_proxy_rust.serving.handoff.protocol.HandoffError: {message}")
}

pub trait ChildProcessContext {
    fn executable(&self) -> PathBuf;
    fn state_root(&self) -> PathBuf;
    fn spawn_process(
        &self,
        executable: &std::path::Path,
        arguments: &[&str],
        environment: &[(String, String)],
    ) -> Result<Child, String> {
        let _ = (executable, arguments, environment);
        Err(error("handoff child spawning is unavailable"))
    }
}

fn signal_number(name: &str) -> Result<i32, String> {
    match name {
        "SIGTERM" => Ok(SIGTERM),
        "SIGKILL" => Ok(SIGKILL),
        _ => Err(error(&format!(
            "handoff stop signal {name} is unavailable on this platform"
        ))),
    }
}

fn encode_ascii_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let adjusted = code - 0x10000;
                    out.push_str(&format!(
                        "\\u{:04x}\\u{:04x}",
                        0xd800 + (adjusted >> 10),
                        0xdc00 + (adjusted & 0x3ff)
                    ));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn encode_ascii_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if n.is_f64() {
                out.push_str(&py_float_repr(n.as_f64().unwrap_or(0.0)));
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else {
                out.push_str(&n.as_u64().unwrap_or(0).to_string());
            }
        }
        Value::String(text) => encode_ascii_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_ascii_json(item, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            out.push('{');
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_ascii_string(key, out);
                out.push(':');
                encode_ascii_json(&o[*key], out);
            }
            out.push('}');
        }
    }
}

pub fn encode_control_message(message: &JsonObject, limit_error: &str) -> Result<Vec<u8>, String> {
    let mut encoded = String::new();
    encode_ascii_json(&Value::Object(message.clone()), &mut encoded);
    encoded.push('\n');
    let bytes = encoded.into_bytes();
    if bytes.len() > HANDOFF_CONTROL_MAX_BYTES {
        return Err(error(limit_error));
    }
    Ok(bytes)
}

fn read_limited_line<R: BufRead + ?Sized>(stream: &mut R, limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let available = stream
            .fill_buf()
            .map_err(|_| error("handoff control pipe read failed"))?;
        if available.is_empty() {
            break;
        }
        if let Some(position) = available.iter().position(|byte| *byte == b'\n') {
            let take = position + 1;
            let room = limit.saturating_sub(out.len());
            out.extend_from_slice(&available[..take.min(room)]);
            stream.consume(take);
            break;
        }
        let room = limit.saturating_sub(out.len());
        if room == 0 {
            let take = available.len();
            stream.consume(take);
            break;
        }
        let take = available.len().min(room);
        out.extend_from_slice(&available[..take]);
        stream.consume(take);
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

fn decode_control_message(
    line: &[u8],
    closed_error: &str,
    limit_error: &str,
    invalid_error: &str,
    object_error: &str,
) -> Result<JsonObject, String> {
    if line.is_empty() {
        return Err(closed_error.to_string());
    }
    if line.len() > HANDOFF_CONTROL_MAX_BYTES || !line.ends_with(b"\n") {
        return Err(error(limit_error));
    }
    let text = std::str::from_utf8(line).map_err(|_| error(invalid_error))?;
    let value: Value = serde_json::from_str(text).map_err(|_| error(invalid_error))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(error(object_error)),
    }
}

mod process;
pub use self::process::{
    listener_from_prepare, probe_health, read_control_message, spawn_child, write_control_message,
};

pub enum Listener {
    Bound(std::net::TcpListener),
    Inherited { fd: i32 },
}

pub struct HandoffChild {
    process: Child,
    input: Option<ChildStdin>,
    output: Option<BufReader<ChildStdout>>,
    send_lock: Mutex<()>,
    events: Option<Receiver<Result<JsonObject, String>>>,
    reader_started: bool,
    runtime_pid: Option<u32>,
    runtime_created_at: Option<f64>,
}

impl HandoffChild {
    pub fn new(mut process: Child) -> Result<Self, String> {
        let input = process
            .stdin
            .take()
            .ok_or_else(|| error("handoff child pipes are unavailable"))?;
        let output = process
            .stdout
            .take()
            .ok_or_else(|| error("handoff child pipes are unavailable"))?;
        Ok(Self {
            process,
            input: Some(input),
            output: Some(BufReader::new(output)),
            send_lock: Mutex::new(()),
            events: None,
            reader_started: false,
            runtime_pid: None,
            runtime_created_at: None,
        })
    }

    pub fn runtime_pid(&self) -> Result<u32, String> {
        self.runtime_pid
            .ok_or_else(|| error("handoff child runtime has not started"))
    }

    pub fn process_id(&self) -> u32 {
        self.process.id()
    }

    pub fn send_message(&mut self, message: &JsonObject) -> Result<(), String> {
        let encoded = encode_control_message(message, "handoff message exceeds the control limit")?;
        let _guard = self
            .send_lock
            .lock()
            .map_err(|_| error("handoff control pipe write failed"))?;
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| error("handoff control pipe write failed"))?;
        input
            .write_all(&encoded)
            .and_then(|()| input.flush())
            .map_err(|_| error("handoff control pipe write failed"))
    }

    fn start_reader(&mut self) {
        if self.reader_started {
            return;
        }
        self.reader_started = true;
        let Some(mut output) = self.output.take() else {
            return;
        };
        let (sender, receiver) = mpsc::channel();
        self.events = Some(receiver);
        std::thread::Builder::new()
            .name("responses-proxy-handoff-reader".to_string())
            .spawn(move || {
                loop {
                    let line = match read_limited_line(&mut output, HANDOFF_CONTROL_MAX_BYTES + 1) {
                        Ok(line) => line,
                        Err(_) => {
                            let _ =
                                sender.send(Err(error("handoff child control pipe read failed")));
                            return;
                        }
                    };
                    let decoded = decode_control_message(
                        &line,
                        &error("handoff child control pipe closed"),
                        "handoff child message exceeds the control limit",
                        "handoff child emitted invalid JSON",
                        "handoff child message must be an object",
                    );
                    match decoded {
                        Ok(message) => {
                            if sender.send(Ok(message)).is_err() {
                                return;
                            }
                        }
                        Err(failure) => {
                            let _ = sender.send(Err(failure));
                            return;
                        }
                    }
                }
            })
            .ok();
    }

    pub fn recv_message(&mut self, timeout: f64) -> Result<JsonObject, String> {
        self.start_reader();
        let wait = Duration::from_secs_f64(timeout.max(0.01));
        let Some(receiver) = self.events.as_ref() else {
            return Err(error("handoff child response timed out"));
        };
        match receiver.recv_timeout(wait) {
            Ok(Ok(message)) => Ok(message),
            Ok(Err(failure)) => Err(failure),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                Err(error("handoff child response timed out"))
            }
        }
    }

    pub fn await_runtime(&mut self, timeout: f64) -> Result<u32, String> {
        let message = self.recv_message(timeout)?;
        let pid_value = message.get("pid");
        let valid_keys = message.len() == 2
            && message.get("type").and_then(Value::as_str) == Some("started")
            && message.contains_key("pid");
        let pid = match pid_value {
            Some(Value::Number(n)) if !n.is_f64() => n.as_u64().and_then(|v| u32::try_from(v).ok()),
            _ => None,
        };
        if !valid_keys || pid.is_none() || pid == Some(0) {
            return Err(error("handoff child STARTED identity mismatch"));
        }
        let pid = pid.unwrap_or(0);
        self.runtime_pid = Some(pid);
        self.runtime_created_at = None;
        Ok(pid)
    }

    fn runtime_exited(&mut self) -> bool {
        let Some(pid) = self.runtime_pid else {
            return true;
        };
        if pid != self.process.id() {
            return false;
        }
        match self.process.try_wait() {
            Ok(Some(_)) => true,
            Ok(None) | Err(_) => false,
        }
    }

    fn stop_bounded(&mut self, sig: i32, timeout: f64) -> bool {
        let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(0.01));
        if !self.runtime_exited() {
            let _ = sig;
            let _ = self.process.kill();
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let _ = self.process.wait_timeout(remaining);
        while !self.runtime_exited() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        matches!(self.process.try_wait(), Ok(Some(_)))
    }

    pub fn terminate_bounded(&mut self, timeout: f64) -> Result<bool, String> {
        let sig = signal_number("SIGTERM")?;
        Ok(self.stop_bounded(sig, timeout))
    }

    pub fn kill_bounded(&mut self, timeout: f64) -> Result<bool, String> {
        let sig = signal_number("SIGKILL")?;
        Ok(self.stop_bounded(sig, timeout))
    }
}

trait WaitTimeout {
    fn wait_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<std::process::ExitStatus>, std::io::Error>;
}

impl WaitTimeout for Child {
    fn wait_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<std::process::ExitStatus>, std::io::Error> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(Some(status));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
