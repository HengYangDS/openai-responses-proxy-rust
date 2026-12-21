//! Child-side protocol-v2 handoff loop.

use std::io::{StdinLock, StdoutLock};
use std::sync::Arc;

use serde_json::Value;

use super::super::super::server::ResilientProxyServer;
use super::support::{expected_serving_health, maps_equal};
use super::*;

fn valid_prepare(message: &Value, context: &Context) -> bool {
    let Value::Object(map) = message else {
        return false;
    };
    let transaction_id = match map.get("transaction_id") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => return false,
    };
    let mut expected = JsonObject::new();
    expected.insert("type".to_string(), Value::String("prepare".to_string()));
    expected.insert(
        "protocol_version".to_string(),
        Value::from(HANDOFF_PROTOCOL_VERSION),
    );
    expected.insert(
        "release".to_string(),
        Value::String((context.release_version)()),
    );
    expected.insert(
        "serving_payload_sha256".to_string(),
        (context.serving_payload_sha256)()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    expected.insert(
        "release_receipt_sha256".to_string(),
        (context.release_receipt_sha256)()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    expected.insert(
        "manifest_sha256".to_string(),
        (context.payload_manifest_sha256)()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    expected.insert(
        "listener_fd".to_string(),
        map.get("listener_fd").cloned().unwrap_or(Value::Null),
    );
    expected.insert("transaction_id".to_string(), Value::String(transaction_id));
    maps_equal(map, &expected)
}

fn read_prepare<R: std::io::BufRead + ?Sized>(
    input_stream: &mut R,
    context: &Context,
) -> Result<JsonObject, String> {
    let message = read_control_message(input_stream)?;
    if !valid_prepare(&Value::Object(message.clone()), context) {
        return Err(handoff_error("handoff PREPARE identity mismatch"));
    }
    Ok(message)
}

fn expect_command<R: std::io::BufRead + ?Sized>(
    input_stream: &mut R,
    expected: &str,
    label: &str,
) -> Result<(), String> {
    let command = read_control_message(input_stream)?;
    if command.len() == 1
        && command.get("type").and_then(Value::as_str) == Some("abort")
        && expected == "finalize"
    {
        return Err(handoff_error("handoff parent aborted before FINALIZE"));
    }
    if !(command.len() == 1 && command.get("type").and_then(Value::as_str) == Some(expected)) {
        return Err(handoff_error(&format!(
            "handoff child did not receive {label}"
        )));
    }
    Ok(())
}

fn listener_port(server: &ResilientProxyServer) -> Result<i64, String> {
    let (_, port) = server.server_address();
    if !(1..=65535).contains(&port) {
        return Err(handoff_error("handoff server has no valid listener port"));
    }
    Ok(port)
}

/// Port of `run_child` (`serving/handoff/transaction.py:560`).
pub fn run_child(context: &Context) -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let mut server: Option<Arc<ResilientProxyServer>> = None;
    let mut serving_thread: Option<std::thread::JoinHandle<()>> = None;
    let result = run_child_inner(
        context,
        &mut input,
        &mut output,
        &mut server,
        &mut serving_thread,
    );
    match result {
        Ok(()) => {
            if let Some(server) = server {
                serve_with_resume(&server, context, serving_thread);
            }
            0
        }
        Err(failure) => {
            let state = lock_session().state.clone();
            (context.log)(&format!(
                "event=handoff_child_failed state={state} exception={}",
                error_class(&failure)
            ));
            if let Some(server) = server {
                if serving_thread.is_some() {
                    server.shutdown();
                    if let Some(thread) = serving_thread.take() {
                        let _ = thread.join();
                    }
                }
                server.server_close();
            }
            1
        }
    }
}

fn run_child_inner(
    context: &Context,
    input: &mut StdinLock<'_>,
    output: &mut StdoutLock<'_>,
    server_slot: &mut Option<Arc<ResilientProxyServer>>,
    serving_slot: &mut Option<std::thread::JoinHandle<()>>,
) -> Result<(), String> {
    let mut started = JsonObject::new();
    started.insert("type".to_string(), Value::String("started".to_string()));
    started.insert("pid".to_string(), Value::from(std::process::id()));
    write_control_message(output, &started)?;
    let prepare_message = read_prepare(input, context)?;
    transition("preparing")?;
    {
        let mut session = lock_session();
        session.transaction_id = prepare_message
            .get("transaction_id")
            .and_then(Value::as_str)
            .map(str::to_string);
        session.child_pid = Some(std::process::id());
        let mut expected = JsonObject::new();
        for key in IDENTITY_FIELDS {
            if let Some(value) = prepare_message.get(key) {
                expected.insert(key.to_string(), value.clone());
            }
        }
        session.expected = Some(expected);
    }
    let listener = listener_from_prepare(&prepare_message)?;
    let server = Arc::new((context.server_factory)(listener)?);
    *server_slot = Some(Arc::clone(&server));
    transition("ready")?;
    let mut child_expected = prepare_message.clone();
    child_expected.insert("pid".to_string(), Value::from(std::process::id()));
    let ready = control_message("ready", &child_expected, true);
    write_control_message(output, &ready)?;
    expect_command(input, "commit", "COMMIT")?;
    transition("committing")?;
    transition("serving")?;
    let serving_server = Arc::clone(&server);
    let handle = std::thread::Builder::new()
        .name("responses-proxy-handoff-serving".to_string())
        .spawn(move || serving_server.serve_forever())
        .map_err(|_| handoff_error("handoff serving thread could not start"))?;
    *serving_slot = Some(handle);
    let port = listener_port(&server)?;
    let expected_health = expected_serving_health(&child_expected);
    probe_health(port, HANDOFF_READY_TIMEOUT_SECONDS, Some(&expected_health))?;
    let serving = control_message("serving", &child_expected, false);
    write_control_message(output, &serving)?;
    expect_command(input, "finalize", "FINALIZE")?;
    transition("finalizing")?;
    transition("finalized")?;
    let finalized = control_message("finalized", &child_expected, false);
    write_control_message(output, &finalized)?;
    Ok(())
}
