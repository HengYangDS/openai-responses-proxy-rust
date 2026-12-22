//! Downstream HTTP framing helpers, ported from `relay/downstream.py`.

use std::cell::RefCell;

use serde_json::{Value, json};

use super::exchange;
use super::{clock, pyobj, telemetry, upstream};
use crate::protocol::protocol as live_response;

pub const HOP_BY_HOP: [&str; 12] = [
    "connection",
    "proxy-connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
    "accept-encoding",
];
const BODILESS_STATUSES: [i64; 2] = [204, 304];
pub const MAX_RESPONSES_JSON_BYTES: i64 = 8 * 1024 * 1024;
pub const DOWNSTREAM_DEADLINE: &str =
    "openai_responses_proxy.relay.downstream.DownstreamDeadlineError";
pub const TRANSPORT_ATTR: &str = "$rust_transport";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportPayload {
    pub status: i64,
    pub payload: Vec<u8>,
    pub content_type: String,
    pub retry_after: Option<String>,
    pub close: bool,
}

thread_local! {
    static TRANSPORT_PAYLOAD: RefCell<Option<TransportPayload>> = const { RefCell::new(None) };
}

pub fn clear_transport_payload() {
    TRANSPORT_PAYLOAD.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

pub fn take_transport_payload() -> Option<TransportPayload> {
    TRANSPORT_PAYLOAD.with(|slot| slot.borrow_mut().take())
}

pub fn call_method_value(object: &Value, name: &str) -> Result<Value, String> {
    let attr = pyobj::get_attr(object, name)?;
    Err(format!(
        "TypeError: '{}' object is not callable",
        pyobj::type_name(&attr)
    ))
}

pub fn call_method(object: &Value, name: &str) -> Result<(), String> {
    call_method_value(object, name).map(|_| ())
}

pub fn write_handler(handler: &Value, data: &[u8]) -> Result<(), String> {
    let wfile = pyobj::get_attr(handler, "wfile")?;
    let write = pyobj::get_attr(&wfile, "write")?;
    let _ = data;
    Err(format!(
        "TypeError: '{}' object is not callable",
        pyobj::type_name(&write)
    ))
}

pub fn error_label(error: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(error)
        && let Some(kind) = value
            .get("$error")
            .and_then(|e| e.get("type"))
            .and_then(Value::as_str)
    {
        return kind.to_string();
    }
    error
        .split_once(':')
        .map_or(error, |(kind, _)| kind)
        .to_string()
}

pub fn end_to_end_fields(headers: &Value) -> Result<Vec<Value>, String> {
    let items = pyobj::dict_items(headers)?;
    let mut named: Vec<String> = Vec::new();
    for (name, value) in &items {
        let name_text = pyobj::str_text(name).ok_or_else(|| pyobj::attr_error(name, "lower"))?;
        if name_text.to_lowercase() == "connection" {
            let value_text =
                pyobj::str_text(value).ok_or_else(|| pyobj::attr_error(value, "split"))?;
            for option in value_text.split(',') {
                named.push(pyobj::py_strip(option).to_lowercase());
            }
        }
    }
    let mut out = Vec::new();
    for (name, value) in items {
        let name_text = pyobj::str_text(&name).ok_or_else(|| pyobj::attr_error(&name, "lower"))?;
        let lower = name_text.to_lowercase();
        if HOP_BY_HOP.contains(&lower.as_str()) || named.contains(&lower) {
            continue;
        }
        out.push(json!({"$tuple": [name, value]}));
    }
    Ok(out)
}

fn handler_send_header(handler: &Value, name: &str, value: &str) -> Result<(), String> {
    let _ = (name, value);
    call_method(handler, "send_header")
}

pub fn send_payload(
    handler: &Value,
    status: i64,
    payload: &[u8],
    content_type: &str,
    retry_after: Option<&str>,
    close: bool,
) -> Result<(), String> {
    if pyobj::has_attr(handler, TRANSPORT_ATTR) {
        TRANSPORT_PAYLOAD.with(|slot| {
            *slot.borrow_mut() = Some(TransportPayload {
                status,
                payload: payload.to_vec(),
                content_type: content_type.to_string(),
                retry_after: retry_after.map(str::to_string),
                close,
            });
        });
        return Ok(());
    }
    call_method(handler, "send_response")?;
    handler_send_header(handler, "Content-Type", content_type)?;
    if let Some(retry_after) = retry_after {
        handler_send_header(handler, "Retry-After", retry_after)?;
    }
    if close {
        handler_send_header(handler, "Connection", "close")?;
    }
    handler_send_header(handler, "Content-Length", &payload.len().to_string())?;
    call_method(handler, "end_headers")?;
    write_handler(handler, payload)
}

fn send_relayed_fields(handler: &Value, status: i64, headers: &Value) -> Result<(), String> {
    let _ = status;
    call_method(handler, "send_response_only")?;
    let mut dated = false;
    for field in end_to_end_fields(headers)? {
        let pair = field.get("$tuple").and_then(Value::as_array);
        if let Some([name, _value]) = pair.map(Vec::as_slice) {
            dated =
                dated || pyobj::str_text(name).is_some_and(|text| text.to_lowercase() == "date");
        }
        call_method(handler, "send_header")?;
    }
    if !dated {
        let _ = call_method_value(handler, "date_time_string")?;
        handler_send_header(handler, "Date", "")?;
    }
    Ok(())
}

pub fn relay_error(
    handler: &Value,
    status: i64,
    headers: &Value,
    payload: &[u8],
) -> Result<(), String> {
    send_relayed_fields(handler, status, headers)?;
    handler_send_header(handler, "Content-Length", &payload.len().to_string())?;
    call_method(handler, "end_headers")?;
    write_handler(handler, payload)
}

pub fn send_stream_headers(handler: &Value, response: &Value) -> Result<(), String> {
    let status = pyobj::get_attr(response, "status")?;
    let status = pyobj::py_int(&status).unwrap_or(0) as i64;
    let headers = pyobj::get_attr(response, "headers")?;
    send_relayed_fields(handler, status, &headers)?;
    handler_send_header(handler, "Transfer-Encoding", "chunked")?;
    call_method(handler, "end_headers")
}

pub fn set_handler_close(exchange: &mut Value) -> Result<(), String> {
    let _ = exchange::get_attr(exchange, "handler")?;
    if let Value::Object(map) = exchange
        && pyobj::instance_name_of(map).is_some()
        && let Some(Value::Object(attrs)) = map.get_mut("attrs")
        && let Some(target) = attrs.get_mut("handler")
    {
        return pyobj::set_attr(target, "close_connection", Value::Bool(true));
    }
    Err(pyobj::setattr_error(exchange, "handler"))
}

pub fn client_closed(exchange: &mut Value) -> Result<(), String> {
    let _ = exchange::get_attr(exchange, "handler")?;
    set_handler_close(exchange)?;
    exchange::exchange_log(exchange, "downstream_client_closed", "")
}

pub fn deadline_exceeded(exchange: &Value) -> Result<(), String> {
    telemetry::record_failure("upstream_deadline_exceeded");
    let handler = exchange::get_attr(exchange, "handler")?;
    let payload = live_response::error_payload(
        "Upstream exchange exceeded its total deadline; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_deadline_exceeded".to_string(),
        None,
        None,
    )?;
    send_payload(&handler, 504, &payload, "application/json", None, false)?;
    exchange::exchange_log(exchange, "upstream_deadline_exceeded", "")
}

pub fn outcome_unknown(
    exchange: &Value,
    attempts: i64,
    reason: &str,
    detail: &str,
) -> Result<(), String> {
    telemetry::record_counter("upstream_outcome_unknown", 1);
    telemetry::record_failure("upstream_outcome_unknown");
    let handler = exchange::get_attr(exchange, "handler")?;
    let payload = live_response::error_payload(
        "Upstream connection ended after the complete request was sent; the provider may have accepted it, so the proxy did not send it again. Retry the turn if it did not complete".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_outcome_unknown".to_string(),
        Some(reason.to_string()),
        Some(attempts),
    )?;
    send_payload(&handler, 502, &payload, "application/json", None, false)?;
    exchange::exchange_log(
        exchange,
        "upstream_outcome_unknown",
        &format!("reason={reason} attempts={attempts} {detail}"),
    )
}

fn invalid_responses_success(exchange: &Value, reason: &str) -> Result<(), String> {
    telemetry::record_counter("invalid_responses_success_bodies", 1);
    telemetry::record_failure("invalid_responses_success_body");
    let handler = exchange::get_attr(exchange, "handler")?;
    let payload = live_response::error_payload(
        "Upstream returned an invalid successful Responses body; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "invalid_responses_success_body".to_string(),
        Some(reason.to_string()),
        None,
    )?;
    send_payload(
        &handler,
        503,
        &payload,
        "application/json",
        Some("3"),
        false,
    )?;
    exchange::exchange_log(
        exchange,
        "invalid_responses_success_body",
        &format!("reason={reason} "),
    )
}

fn decode_bytes(value: &Value) -> Option<Vec<u8>> {
    let Value::Object(map) = value else {
        return None;
    };
    let Value::Array(items) = map.get("$bytes")? else {
        return None;
    };
    Some(
        items
            .iter()
            .filter_map(Value::as_u64)
            .map(|b| b as u8)
            .collect(),
    )
}

fn is_invalid_json_error(error: &str) -> bool {
    error.starts_with("ValueError:") || error.starts_with("TypeError:")
}

pub fn relay_responses_json(exchange: &Value, response: &Value) -> Result<(), String> {
    let deadline = exchange::get_attr(exchange, "deadline")
        .ok()
        .and_then(|v| pyobj::py_float(&v))
        .unwrap_or(f64::NAN);
    let read = upstream::read_body(response, deadline, MAX_RESPONSES_JSON_BYTES);
    let validated = match read {
        Ok(body) => live_response::validate_json_response(body),
        Err(error) => Err(error),
    };
    upstream::close_quietly(response);
    let (payload, status) = match validated {
        Ok(value) => {
            let parts = value
                .get("$tuple")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let payload = parts.first().and_then(decode_bytes).unwrap_or_default();
            let status = parts
                .get(1)
                .and_then(pyobj::str_text)
                .unwrap_or_else(|| "completed".to_string());
            (payload, status)
        }
        Err(error) => {
            if exchange::is_exchange_deadline(&error) {
                deadline_exceeded(exchange)?;
                return Ok(());
            }
            let reason = if error.starts_with(upstream::RESPONSE_SIZE) {
                "response_too_large".to_string()
            } else if error.starts_with(upstream::INCOMPLETE_READ) {
                "incomplete_read".to_string()
            } else if is_invalid_json_error(&error) {
                "invalid_terminal_json".to_string()
            } else {
                error_label(&error)
            };
            invalid_responses_success(exchange, &reason)?;
            return Ok(());
        }
    };
    let handler = exchange::get_attr(exchange, "handler")?;
    let status_value = pyobj::get_attr(response, "status")?;
    let code = pyobj::py_int(&status_value).unwrap_or(0) as i64;
    send_payload(&handler, code, &payload, "application/json", None, false)?;
    telemetry::record_counter("responses_completed", 1);
    exchange::input_variant_accepted(exchange)?;
    exchange::provider_bound_accepted(exchange)?;
    exchange::exchange_log(exchange, "json_terminal", &format!("status={status} "))
}

fn arm_write_timeout(
    handler: &Value,
    deadline: f64,
    original_timeout: Option<f64>,
) -> Result<(), String> {
    let remaining = deadline - clock::monotonic();
    if remaining <= 0.0 {
        return Err(upstream::exchange_deadline(
            "catalog downstream deadline expired",
        ));
    }
    let _ = original_timeout;
    let connection = pyobj::get_attr(handler, "connection")?;
    call_method(&connection, "settimeout")
}

pub fn send_catalog_failure(
    handler: &mut Value,
    status: i64,
    code: &str,
    timeout: f64,
) -> Result<(), String> {
    let connection = pyobj::get_attr(handler, "connection")?;
    let previous = call_method_value(&connection, "gettimeout")?;
    pyobj::set_attr(handler, "close_connection", Value::Bool(true))?;
    let previous_timeout = pyobj::py_float(&previous);
    let deadline = clock::monotonic() + timeout;
    let attempt = (|| -> Result<(), String> {
        arm_write_timeout(handler, deadline, previous_timeout)?;
        let payload = live_response::error_payload(
            "Upstream model catalog unavailable; retry discovery shortly".to_string(),
            "upstream_unavailable".to_string(),
            code.to_string(),
            None,
            None,
        )?;
        send_payload(handler, status, &payload, "application/json", None, true)
    })();
    let restored = call_method(&connection, "settimeout");
    match attempt {
        Ok(()) => restored,
        Err(error) => {
            if error.starts_with("OSError:") {
                restored
            } else {
                Err(error)
            }
        }
    }
}

type FailureLogger<'a> = &'a mut dyn FnMut(&str) -> Result<(), String>;

pub fn relay_readonly_body(
    handler: &Value,
    response: &Value,
    deadline: f64,
    max_bytes: i64,
    log_failure: FailureLogger<'_>,
    mut deadline_failure: Option<FailureLogger<'_>>,
) -> Result<(), String> {
    let connection = pyobj::get_attr(handler, "connection")?;
    let previous = call_method_value(&connection, "gettimeout")?;
    let previous_timeout = pyobj::py_float(&previous);
    let mut remaining_bytes = max_bytes;
    let mut committed = false;
    let outcome = (|| -> Result<(), String> {
        arm_write_timeout(handler, deadline, previous_timeout)?;
        let status = pyobj::get_attr(response, "status")?;
        let status_code = pyobj::py_int(&status).unwrap_or(0) as i64;
        let headers = pyobj::get_attr(response, "headers")?;
        if BODILESS_STATUSES.contains(&status_code) {
            send_relayed_fields(handler, status_code, &headers)?;
            call_method(handler, "end_headers")?;
            committed = true;
            return Ok(());
        }
        send_stream_headers(handler, response)?;
        committed = true;
        loop {
            let want = 8192i64.min(remaining_bytes.saturating_add(1));
            let (chunk, terminal) = match upstream::read_chunk(response, deadline, want, None) {
                Ok(chunk) => (chunk, false),
                Err(error) if error.starts_with(upstream::INCOMPLETE_READ) => (Vec::new(), true),
                Err(error) => return Err(error),
            };
            let overflow = chunk.len() as i64 > remaining_bytes;
            let chunk: Vec<u8> = chunk
                .into_iter()
                .take(remaining_bytes.max(0) as usize)
                .collect();
            if !chunk.is_empty() {
                arm_write_timeout(handler, deadline, previous_timeout)?;
                let mut frame = format!("{:X}\r\n", chunk.len()).into_bytes();
                frame.extend_from_slice(&chunk);
                frame.extend_from_slice(b"\r\n");
                write_handler(handler, &frame)?;
                remaining_bytes -= chunk.len() as i64;
            }
            if overflow {
                log_failure("reason=overflow")?;
                return Ok(());
            }
            if terminal {
                log_failure("reason=incomplete_read")?;
                return Ok(());
            }
            if chunk.is_empty() {
                break;
            }
        }
        arm_write_timeout(handler, deadline, previous_timeout)?;
        write_handler(handler, b"0\r\n\r\n")
    })();
    upstream::close_quietly(response);
    let _ = call_method(&connection, "settimeout");
    match outcome {
        Ok(()) => Ok(()),
        Err(error) if exchange::is_exchange_deadline(&error) => {
            if !committed && let Some(callback) = deadline_failure.as_mut() {
                return callback(&error);
            }
            log_failure(&format!("exception={} ", error_label(&error)))
        }
        Err(error) => log_failure(&format!("exception={} ", error_label(&error))),
    }
}
