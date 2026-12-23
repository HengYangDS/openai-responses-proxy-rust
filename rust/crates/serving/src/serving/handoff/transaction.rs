//! Protocol-v2 rolling handoff, ported from `serving/handoff/transaction.py`.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::super::identity::{LoadedPayloadIdentity, py_eq};
use super::super::server::ResilientProxyServer;
use super::protocol::{
    ChildProcessContext, HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS, HANDOFF_PROTOCOL_VERSION,
    HandoffChild, JsonObject, Listener, error as protocol_error, listener_from_prepare,
    probe_health, read_control_message, spawn_child, write_control_message,
};

pub const HANDOFF_READY_TIMEOUT_SECONDS: f64 = 30.0;
pub const HANDOFF_DEFAULT_LEASE_SECONDS: f64 = 30.0;
pub const HANDOFF_OUTCOME_WAIT_MARGIN_SECONDS: f64 = 1.0;
pub const SELECTED_GENERATION_HANDOFF_CAPABILITY: &str = "selected-generation-handoff";
pub const ADMISSION_PRESERVING_HANDOFF_CAPABILITY: &str = "admission-preserving-handoff";
const IDENTITY_FIELDS: [&str; 5] = [
    "transaction_id",
    "release",
    "serving_payload_sha256",
    "release_receipt_sha256",
    "manifest_sha256",
];

pub fn handoff_error(message: &str) -> String {
    protocol_error(message)
}

pub fn conflict_error(message: &str) -> String {
    format!(
        "openai_responses_proxy_rust.serving.handoff.transaction.HandoffConflictError: {message}"
    )
}

pub fn expired_error(message: &str) -> String {
    format!(
        "openai_responses_proxy_rust.serving.handoff.transaction.HandoffRequestExpiredError: {message}"
    )
}

pub fn monotonic() -> f64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_secs_f64()
}

pub type SpawnProcess = Arc<
    dyn Fn(&std::path::Path, &[&str], &[(String, String)]) -> Result<std::process::Child, String>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub struct Context {
    pub executable: PathBuf,
    pub state_root: PathBuf,
    pub successor_executable: Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>,
    pub release_version: Arc<dyn Fn() -> String + Send + Sync>,
    pub serving_payload_sha256: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub release_receipt_sha256: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub payload_manifest_sha256: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub committed_payload: Arc<dyn Fn() -> Option<LoadedPayloadIdentity> + Send + Sync>,
    pub response_gate_lock: Arc<Mutex<()>>,
    pub active_responses: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub active_handlers: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    pub server_factory: Arc<dyn Fn(Listener) -> Result<ResilientProxyServer, String> + Send + Sync>,
    pub spawn_process: Option<SpawnProcess>,
}

impl ChildProcessContext for Context {
    fn executable(&self) -> PathBuf {
        self.executable.clone()
    }
    fn state_root(&self) -> PathBuf {
        self.state_root.clone()
    }
    fn spawn_process(
        &self,
        executable: &std::path::Path,
        arguments: &[&str],
        environment: &[(String, String)],
    ) -> Result<std::process::Child, String> {
        match &self.spawn_process {
            Some(spawn) => spawn(executable, arguments, environment),
            None => Err(handoff_error("handoff child spawning is unavailable")),
        }
    }
}

pub struct PreparedHandoff {
    pub child: HandoffChild,
    pub expected: JsonObject,
    pub timeout_seconds: f64,
    pub lease_seconds: f64,
}

struct Session {
    state: String,
    transaction_id: Option<String>,
    child_pid: Option<u32>,
    outcome: Option<String>,
    lease_seconds: f64,
    timeout_seconds: f64,
    drain_deadline: Option<f64>,
    recovering: bool,
    expected: Option<JsonObject>,
}

impl Session {
    fn idle() -> Self {
        Self {
            state: "idle".to_string(),
            transaction_id: None,
            child_pid: None,
            outcome: None,
            lease_seconds: HANDOFF_DEFAULT_LEASE_SECONDS,
            timeout_seconds: 1.0,
            drain_deadline: None,
            recovering: false,
            expected: None,
        }
    }
}

mod child;
mod support;

pub use self::child::run_child;
pub use self::support::error_class;
pub use self::support::{abort, discard_preparation};
use self::support::{control_message, expect_child_phase, is_handoff_error};

static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(|| Mutex::new(Session::idle()));
static OUTCOME_READY: LazyLock<(Mutex<bool>, Condvar)> =
    LazyLock::new(|| (Mutex::new(false), Condvar::new()));

fn lock_session() -> std::sync::MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Port of `validate_transition` (`serving/handoff/transaction.py:115`).
pub fn validate_transition(current_state: &str, target_state: &str) -> bool {
    let allowed: &[&str] = match current_state {
        "idle" => &["preparing"],
        "preparing" => &["ready", "aborting"],
        "ready" => &["committing", "aborting"],
        "committing" => &["serving", "aborting"],
        "serving" => &["finalizing", "aborting"],
        "finalizing" => &["finalized", "aborting"],
        "finalized" => &["idle"],
        "aborting" => &["rolled_back"],
        "rolled_back" => &["idle"],
        _ => &[],
    };
    allowed.contains(&target_state)
}

fn reset_locked(session: &mut Session) {
    *session = Session::idle();
    if let Ok(mut ready) = OUTCOME_READY.0.lock() {
        *ready = false;
    }
}

/// Port of `reset_session_to_idle` (`serving/handoff/transaction.py:120`).
pub fn reset_session_to_idle() {
    let mut session = lock_session();
    reset_locked(&mut session);
}

fn transition_locked(session: &mut Session, target: &str) -> Result<(), String> {
    let current = session.state.clone();
    if !validate_transition(&current, target) {
        return Err(handoff_error(&format!(
            "illegal handoff transition {current}->{target}"
        )));
    }
    session.state = target.to_string();
    Ok(())
}

fn transition(target: &str) -> Result<(), String> {
    let mut session = lock_session();
    transition_locked(&mut session, target)
}

/// Port of `disk_payload_matches_expected` (`serving/handoff/transaction.py:143`).
pub fn disk_payload_matches_expected(expected: &JsonObject, context: &Context) -> bool {
    let Some(committed) = (context.committed_payload)() else {
        return false;
    };
    let handoff = committed.handoff();
    handoff.iter().all(|(key, value)| {
        expected
            .get(key)
            .is_some_and(|expected_value| py_eq(expected_value, value))
    })
}

/// Port of `runtime_identity` (`serving/handoff/transaction.py:152`).
pub fn runtime_identity(context: &Context) -> Map<String, Value> {
    let session = lock_session();
    let _gate = context
        .response_gate_lock
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let state = session.state.clone();
    let mut out = Map::new();
    out.insert("pid".to_string(), Value::from(std::process::id()));
    out.insert(
        "handoff_protocol_version".to_string(),
        Value::from(HANDOFF_PROTOCOL_VERSION),
    );
    out.insert("accepting".to_string(), Value::Bool(true));
    out.insert("draining".to_string(), Value::Bool(false));
    out.insert(
        "handoff_capabilities".to_string(),
        json!([
            SELECTED_GENERATION_HANDOFF_CAPABILITY,
            ADMISSION_PRESERVING_HANDOFF_CAPABILITY
        ]),
    );
    out.insert(
        "handoff_transaction_id".to_string(),
        session
            .transaction_id
            .clone()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    out.insert("handoff_state".to_string(), Value::String(state));
    out.insert(
        "payload_manifest_sha256".to_string(),
        (context.payload_manifest_sha256)()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    out.insert(
        "active_handlers".to_string(),
        Value::from((context.active_handlers)()),
    );
    out
}

fn require_begin_in_time(accepted_at: Option<f64>, timeout_seconds: f64) -> Result<(), String> {
    if accepted_at.is_none_or(|accepted| monotonic() > accepted + timeout_seconds) {
        return Err(expired_error(
            "handoff request reached its begin after its timeout",
        ));
    }
    Ok(())
}

fn begin_preparing(
    session: &mut Session,
    expected: &JsonObject,
    timeout_seconds: f64,
    lease_seconds: f64,
) -> Result<(), String> {
    transition_locked(session, "preparing")?;
    session.transaction_id = expected
        .get("transaction_id")
        .and_then(Value::as_str)
        .map(str::to_string);
    session.child_pid = None;
    session.outcome = None;
    session.lease_seconds = lease_seconds;
    session.timeout_seconds = timeout_seconds;
    if let Ok(mut ready) = OUTCOME_READY.0.lock() {
        *ready = false;
    }
    Ok(())
}

/// Port of `prepare` (`serving/handoff/transaction.py:304`).
pub fn prepare(
    server: &ResilientProxyServer,
    expected: &JsonObject,
    context: &Context,
    accepted_at: Option<f64>,
    timeout_seconds: f64,
    lease_seconds: f64,
) -> Result<PreparedHandoff, String> {
    let complete = IDENTITY_FIELDS.iter().all(|key| {
        expected
            .get(*key)
            .is_some_and(|value| matches!(value, Value::String(text) if !text.is_empty()))
    });
    if !complete {
        return Err(handoff_error("handoff request identity is incomplete"));
    }
    {
        let mut session = lock_session();
        require_begin_in_time(accepted_at, timeout_seconds)?;
        if session.state == "finalized" && session.outcome.is_none() {
            reset_locked(&mut session);
        }
        if session.state == "aborting" || session.recovering {
            return Err(conflict_error("handoff is already in progress"));
        }
        if session.state != "idle" || session.outcome.as_deref() == Some("finalized") {
            return Err(conflict_error("handoff is already in progress"));
        }
        begin_preparing(&mut session, expected, timeout_seconds, lease_seconds)?;
    }
    let executable = match (context.successor_executable)() {
        Ok(executable) => executable,
        Err(failure) => {
            let _ = discard_preparation(None);
            return Err(failure);
        }
    };
    let mut child_context = context.clone();
    child_context.executable = executable;
    let mut child = match spawn_child(server.listener(), expected, &child_context, timeout_seconds)
    {
        Ok(child) => child,
        Err(failure) => {
            let _ = discard_preparation(None);
            return Err(if is_handoff_error(&failure) {
                failure
            } else {
                handoff_error("handoff child preparation failed")
            });
        }
    };
    let mut child_expected = expected.clone();
    let pid = match child.runtime_pid() {
        Ok(pid) => pid,
        Err(failure) => {
            let _ = discard_preparation(Some(&mut child));
            return Err(failure);
        }
    };
    child_expected.insert("pid".to_string(), Value::from(pid));
    let prepared = (|| -> Result<(), String> {
        expect_child_phase(&mut child, &child_expected, "ready", timeout_seconds)?;
        let mut session = lock_session();
        session.child_pid = Some(pid);
        session.expected = Some(expected.clone());
        transition_locked(&mut session, "ready")
    })();
    if let Err(failure) = prepared {
        let _ = discard_preparation(Some(&mut child));
        return Err(if is_handoff_error(&failure) {
            failure
        } else {
            handoff_error("handoff child preparation failed")
        });
    }
    Ok(PreparedHandoff {
        child,
        expected: expected.clone(),
        timeout_seconds,
        lease_seconds,
    })
}

fn set_outcome(outcome: &str) {
    let mut session = lock_session();
    session.outcome = Some(outcome.to_string());
    if let Ok(mut ready) = OUTCOME_READY.0.lock() {
        *ready = true;
        OUTCOME_READY.1.notify_all();
    }
}

fn record_finalized() -> Result<(), String> {
    let mut session = lock_session();
    let current = session.state.clone();
    if !validate_transition(&current, "finalized") {
        return Err(handoff_error(&format!(
            "illegal handoff transition {current}->finalized"
        )));
    }
    session.state = "finalized".to_string();
    session.outcome = Some("finalized".to_string());
    if let Ok(mut ready) = OUTCOME_READY.0.lock() {
        *ready = true;
        OUTCOME_READY.1.notify_all();
    }
    Ok(())
}

/// Port of `commit` (`serving/handoff/transaction.py:403`).
pub fn commit(
    server: &ResilientProxyServer,
    prepared: &mut PreparedHandoff,
    context: &Context,
) -> String {
    let child = &mut prepared.child;
    let expected = &prepared.expected;
    let timeout_seconds = prepared.timeout_seconds;
    let mut child_expected = expected.clone();
    if let Ok(pid) = child.runtime_pid() {
        child_expected.insert("pid".to_string(), Value::from(pid));
    }
    let mut accept_stopped = false;
    let mut phase = "shutdown";
    let result = (|| -> Result<(), String> {
        transition("committing")?;
        {
            let mut session = lock_session();
            session.drain_deadline = Some(monotonic() + prepared.lease_seconds);
        }
        server.shutdown();
        accept_stopped = true;
        phase = "serving";
        let mut message = JsonObject::new();
        message.insert("type".to_string(), Value::String("commit".to_string()));
        child.send_message(&message)?;
        expect_child_phase(child, &child_expected, "serving", timeout_seconds)?;
        transition("serving")?;
        phase = "finalize";
        transition("finalizing")?;
        let mut message = JsonObject::new();
        message.insert("type".to_string(), Value::String("finalize".to_string()));
        child.send_message(&message)?;
        expect_child_phase(child, &child_expected, "finalized", timeout_seconds)?;
        record_finalized()
    })();
    match result {
        Ok(()) => "finalized".to_string(),
        Err(failure) => {
            (context.log)(&format!(
                "event=handoff_commit_failed phase={phase} exception={}",
                error_class(&failure)
            ));
            let outcome = match abort(child) {
                Ok(()) => "rolled_back",
                Err(_) => "abort_unconfirmed",
            };
            set_outcome(outcome);
            if !accept_stopped {
                server.shutdown();
            }
            outcome.to_string()
        }
    }
}

fn wait_for_handoff_outcome(context: &Context) -> (Option<String>, Option<f64>) {
    let (state, outcome, timeout) = {
        let session = lock_session();
        (
            session.state.clone(),
            session.outcome.clone(),
            session.timeout_seconds,
        )
    };
    if outcome.is_none() && state == "idle" {
        return (None, None);
    }
    if outcome.is_none()
        && let Ok(ready) = OUTCOME_READY.0.lock()
        && !*ready
    {
        let wait = Duration::from_secs_f64(
            2.0 * timeout
                + 2.0 * HANDOFF_CHILD_EXIT_TIMEOUT_SECONDS
                + HANDOFF_OUTCOME_WAIT_MARGIN_SECONDS,
        );
        let _ = OUTCOME_READY.1.wait_timeout(ready, wait);
    }
    let (outcome, deadline, state) = {
        let session = lock_session();
        (
            session.outcome.clone(),
            session.drain_deadline,
            session.state.clone(),
        )
    };
    if outcome.is_none() {
        (context.log)(&format!("event=handoff_outcome_missing state={state}"));
    }
    (outcome, deadline)
}

fn finish_old_listener(context: &Context, deadline: Option<f64>) {
    let drain_deadline = deadline.unwrap_or_else(monotonic);
    let active = {
        let _gate = context
            .response_gate_lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        (context.active_responses)().max((context.active_handlers)())
    };
    let mut active = active;
    while active > 0 && monotonic() < drain_deadline {
        std::thread::sleep(Duration::from_millis(50));
        let _gate = context
            .response_gate_lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        active = (context.active_responses)().max((context.active_handlers)());
    }
    if active > 0 {
        (context.log)(&format!(
            "event=handoff_old_drain_expired remaining_active={active}"
        ));
    }
}

/// Port of `serve_with_resume` (`serving/handoff/transaction.py:490`).
pub fn serve_with_resume(
    server: &Arc<ResilientProxyServer>,
    context: &Context,
    initial_serving_thread: Option<std::thread::JoinHandle<()>>,
) {
    if let Some(thread) = initial_serving_thread {
        let _ = thread.join();
    } else {
        server.serve_forever();
    }
    let mut outcome;
    let mut deadline;
    loop {
        (outcome, deadline) = wait_for_handoff_outcome(context);
        if outcome.as_deref() != Some("rolled_back") {
            break;
        }
        reset_session_to_idle();
        server.serve_forever();
    }
    match outcome.as_deref() {
        Some("finalized") => finish_old_listener(context, deadline),
        Some("abort_unconfirmed") => {
            (context.log)("event=handoff_abort_unconfirmed action=old_listener_exit");
        }
        Some(_) => {
            (context.log)("event=handoff_outcome_unconfirmed action=old_listener_exit");
        }
        None => {}
    }
}
