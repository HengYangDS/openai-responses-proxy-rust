//! Downstream HTTP framing helpers.

use serde_json::{Value, json};

use super::exchange;
use super::exchange_state::Exchange;
use super::transport::DownstreamTransport;
use super::{clock, encoded, operational_log, telemetry, upstream};
use openai_responses_proxy_rust_protocol::protocol;
use openai_responses_proxy_rust_runtime::errors;

pub(crate) const HOP_BY_HOP: [&str; 12] = [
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
pub(crate) const MAX_RESPONSES_JSON_BYTES: i64 = 8 * 1024 * 1024;
pub use openai_responses_proxy_rust_runtime::errors::DOWNSTREAM_DEADLINE;

pub(crate) fn write_handler(
    transport: &dyn DownstreamTransport,
    data: &[u8],
) -> errors::Result<()> {
    transport.write(data)
}

pub(crate) fn end_to_end_fields(headers: &Value) -> errors::Result<Vec<Value>> {
    let items = encoded::dict_items(headers)?;
    let mut named: Vec<String> = Vec::new();
    for (name, value) in &items {
        let name_text =
            encoded::str_text(name).ok_or_else(|| encoded::attr_error(name, "lower"))?;
        if name_text.to_lowercase() == "connection" {
            let value_text =
                encoded::str_text(value).ok_or_else(|| encoded::attr_error(value, "split"))?;
            for option in value_text.split(',') {
                named.push(encoded::strip_space(option).to_lowercase());
            }
        }
    }
    let mut out = Vec::new();
    for (name, value) in items {
        let name_text =
            encoded::str_text(&name).ok_or_else(|| encoded::attr_error(&name, "lower"))?;
        let lower = name_text.to_lowercase();
        if HOP_BY_HOP.contains(&lower.as_str()) || named.contains(&lower) {
            continue;
        }
        out.push(json!({"$tuple": [name, value]}));
    }
    Ok(out)
}

pub(crate) fn send_payload(
    transport: &dyn DownstreamTransport,
    status: i64,
    payload: &[u8],
    content_type: &str,
    retry_after: Option<&str>,
    close: bool,
) -> errors::Result<()> {
    transport.send_response(status, false)?;
    transport.send_header("Content-Type", content_type)?;
    if let Some(retry_after) = retry_after {
        transport.send_header("Retry-After", retry_after)?;
    }
    if close {
        transport.send_header("Connection", "close")?;
    }
    transport.send_header("Content-Length", &payload.len().to_string())?;
    transport.end_headers()?;
    transport.write(payload)?;
    if close {
        transport.set_close();
    }
    Ok(())
}

/// Send one JSON payload bounded by the remaining exchange deadline.
pub(super) fn send_json_with_deadline(
    transport: &dyn DownstreamTransport,
    deadline: f64,
    status: i64,
    payload: &[u8],
    retry_after: Option<&str>,
) -> errors::Result<()> {
    with_write_deadline(transport, deadline, || {
        send_payload(
            transport,
            status,
            payload,
            "application/json",
            retry_after,
            false,
        )
    })
}

fn send_relayed_fields(
    transport: &dyn DownstreamTransport,
    status: i64,
    headers: &Value,
) -> errors::Result<()> {
    transport.send_response(status, true)?;
    let mut dated = false;
    for field in end_to_end_fields(headers)? {
        let pair = field.get("$tuple").and_then(Value::as_array);
        let Some([name, value]) = pair.map(Vec::as_slice) else {
            continue;
        };
        let name_text = encoded::str_text(name).unwrap_or_default();
        dated = dated || name_text.to_lowercase() == "date";
        let value_text = encoded::str_text(value).unwrap_or_default();
        transport.send_header(&name_text, &value_text)?;
    }
    if !dated {
        transport.send_header("Date", &transport.date_time_string())?;
    }
    Ok(())
}

pub(crate) fn send_unreadable_error_body(
    exchange: &Exchange,
    transport: &dyn DownstreamTransport,
    request_id: i64,
    path: &str,
    reason: &str,
) -> errors::Result<()> {
    telemetry::record_failure("upstream_error_body_unreadable");
    let body = protocol::error_payload(
        "Upstream error body could not be read safely; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_error_body_unreadable".to_string(),
        Some(reason.to_string()),
        None,
    )?;
    send_json_with_deadline(transport, exchange.deadline, 502, &body, None)?;
    exchange::exchange_log(
        exchange,
        "upstream_error_body_unreadable",
        &format!("reason={reason} "),
    )?;
    operational_log::log(&format!(
        "req={request_id} event=sse_degraded_reopen_error_body_unreadable reason={reason} path={}",
        operational_log::safe_request_path(path),
    ));
    Ok(())
}

pub(crate) fn relay_error(
    transport: &dyn DownstreamTransport,
    deadline: f64,
    status: i64,
    headers: &Value,
    payload: &[u8],
) -> errors::Result<()> {
    with_write_deadline(transport, deadline, || {
        send_relayed_fields(transport, status, headers)?;
        transport.send_header("Content-Length", &payload.len().to_string())?;
        transport.end_headers()?;
        transport.write(payload)
    })
}

pub(crate) fn send_stream_headers(
    transport: &dyn DownstreamTransport,
    response: &Value,
) -> errors::Result<()> {
    let status = encoded::get_attr(response, "status")?;
    let status = encoded::as_int(&status).unwrap_or(0) as i64;
    let headers = encoded::get_attr(response, "headers")?;
    send_relayed_fields(transport, status, &headers)?;
    transport.send_header("Transfer-Encoding", "chunked")?;
    transport.end_headers()
}

pub(crate) fn client_closed(
    exchange: &Exchange,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    transport.set_close();
    exchange::exchange_log(exchange, "downstream_client_closed", "")
}

pub(crate) fn deadline_exceeded(
    exchange: &Exchange,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    telemetry::record_failure("upstream_deadline_exceeded");
    let payload = protocol::error_payload(
        "Upstream exchange exceeded its total deadline; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_deadline_exceeded".to_string(),
        None,
        None,
    )?;
    let write_deadline = clock::monotonic() + super::settings::catalog_timeout().get();
    send_json_with_deadline(transport, write_deadline, 504, &payload, None)?;
    exchange::exchange_log(exchange, "upstream_deadline_exceeded", "")
}

pub(crate) fn outcome_unknown(
    exchange: &Exchange,
    transport: &dyn DownstreamTransport,
    attempts: i64,
    reason: &str,
    detail: &str,
) -> errors::Result<()> {
    telemetry::record_counter("upstream_outcome_unknown", 1);
    telemetry::record_failure("upstream_outcome_unknown");
    let payload = protocol::error_payload(
        "Upstream connection ended after the complete request was sent; the provider may have accepted it, so the proxy did not send it again. Retry the turn if it did not complete".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_outcome_unknown".to_string(),
        Some(reason.to_string()),
        Some(attempts),
    )?;
    send_json_with_deadline(transport, exchange.deadline, 502, &payload, None)?;
    exchange::exchange_log(
        exchange,
        "upstream_outcome_unknown",
        &format!("reason={reason} attempts={attempts} {detail}"),
    )
}

fn invalid_responses_success(
    exchange: &Exchange,
    transport: &dyn DownstreamTransport,
    reason: &str,
) -> errors::Result<()> {
    telemetry::record_counter("invalid_responses_success_bodies", 1);
    telemetry::record_failure("invalid_responses_success_body");
    let payload = protocol::error_payload(
        "Upstream returned an invalid successful Responses body; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "invalid_responses_success_body".to_string(),
        Some(reason.to_string()),
        None,
    )?;
    send_json_with_deadline(transport, exchange.deadline, 503, &payload, Some("3"))?;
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

fn is_invalid_json_error(error: &errors::ProductError) -> bool {
    error.is_class(errors::INVALID_VALUE) || error.is_class(errors::INVALID_TYPE)
}

pub(crate) fn relay_responses_json(
    exchange: &Exchange,
    response: &Value,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    let deadline = exchange.deadline;
    let read = upstream::read_body(response, deadline, MAX_RESPONSES_JSON_BYTES);
    let validated = match read {
        Ok(body) => protocol::validate_json_response(body),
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
                .and_then(encoded::str_text)
                .unwrap_or_else(|| "completed".to_string());
            (payload, status)
        }
        Err(error) => {
            if exchange::is_exchange_deadline(&error) {
                deadline_exceeded(exchange, transport)?;
                return Ok(());
            }
            let reason = if error.is_class(upstream::RESPONSE_SIZE) {
                "response_too_large".to_string()
            } else if error.is_class(upstream::INCOMPLETE_RESPONSE) {
                "incomplete_read".to_string()
            } else if is_invalid_json_error(&error) {
                "invalid_terminal_json".to_string()
            } else {
                error.class().to_string()
            };
            invalid_responses_success(exchange, transport, &reason)?;
            return Ok(());
        }
    };
    let status_value = encoded::get_attr(response, "status")?;
    let code = encoded::as_int(&status_value).unwrap_or(0) as i64;
    send_json_with_deadline(transport, deadline, code, &payload, None)?;
    if status == "completed" {
        telemetry::record_counter("responses_completed", 1);
    } else {
        telemetry::record_failure("response_incomplete");
    }
    exchange::input_variant_accepted(exchange)?;
    exchange::provider_bound_accepted(exchange)?;
    exchange::exchange_log(exchange, "json_terminal", &format!("status={status} "))
}

fn arm_write_timeout(
    transport: &dyn DownstreamTransport,
    deadline: f64,
    original_timeout: Option<f64>,
) -> errors::Result<()> {
    let remaining = deadline - clock::monotonic();
    if remaining <= 0.0 {
        return Err(upstream::exchange_deadline(
            "catalog downstream deadline expired",
        ));
    }
    let timeout = match original_timeout {
        Some(original) => original.min(remaining),
        None => remaining,
    };
    transport.set_timeout(Some(timeout))
}

/// Run one downstream write bounded by the remaining exchange deadline.
pub(crate) fn with_write_deadline<T>(
    transport: &dyn DownstreamTransport,
    deadline: f64,
    write: impl FnOnce() -> errors::Result<T>,
) -> errors::Result<T> {
    let previous_timeout = transport.get_timeout()?;
    let remaining = deadline - clock::monotonic();
    if remaining <= 0.0 {
        return Err(errors::labelled(
            DOWNSTREAM_DEADLINE,
            "downstream write deadline expired",
        ));
    }
    let timeout = match previous_timeout {
        Some(original) => original.min(remaining),
        None => remaining,
    };
    transport.set_timeout(Some(timeout))?;
    let result = write();
    let restored = transport.set_timeout(previous_timeout);
    match result {
        Ok(value) => {
            restored?;
            Ok(value)
        }
        Err(error) => {
            let _ = restored;
            Err(error)
        }
    }
}

pub(crate) fn send_catalog_failure(
    transport: &dyn DownstreamTransport,
    status: i64,
    code: &str,
    timeout: f64,
) -> errors::Result<()> {
    let previous_timeout = transport.get_timeout()?;
    transport.set_close();
    let deadline = clock::monotonic() + timeout;
    let attempt = (|| -> errors::Result<()> {
        arm_write_timeout(transport, deadline, previous_timeout)?;
        let payload = protocol::error_payload(
            "Upstream model catalog unavailable; retry discovery shortly".to_string(),
            "upstream_unavailable".to_string(),
            code.to_string(),
            None,
            None,
        )?;
        send_payload(transport, status, &payload, "application/json", None, true)
    })();
    let restored = transport.set_timeout(previous_timeout);
    match attempt {
        Ok(()) => restored,
        Err(error) => {
            if error.is_class(errors::IO) {
                restored
            } else {
                Err(error)
            }
        }
    }
}

type FailureLogger<'a> = &'a mut dyn FnMut(&str) -> errors::Result<()>;

pub(crate) fn relay_readonly_body(
    transport: &dyn DownstreamTransport,
    response: &Value,
    deadline: f64,
    max_bytes: i64,
    log_failure: FailureLogger<'_>,
    mut deadline_failure: Option<FailureLogger<'_>>,
) -> errors::Result<()> {
    let previous_timeout = transport.get_timeout()?;
    let mut remaining_bytes = max_bytes;
    let mut committed = false;
    let outcome = (|| -> errors::Result<()> {
        arm_write_timeout(transport, deadline, previous_timeout)?;
        let status = encoded::get_attr(response, "status")?;
        let status_code = encoded::as_int(&status).unwrap_or(0) as i64;
        let headers = encoded::get_attr(response, "headers")?;
        if BODILESS_STATUSES.contains(&status_code) {
            send_relayed_fields(transport, status_code, &headers)?;
            transport.end_headers()?;
            committed = true;
            return Ok(());
        }
        send_stream_headers(transport, response)?;
        committed = true;
        loop {
            let want = 8192i64.min(remaining_bytes.saturating_add(1));
            let (chunk, terminal) = match upstream::read_chunk(response, deadline, want, None) {
                Ok(chunk) => (chunk, false),
                Err(error) if error.is_class(upstream::INCOMPLETE_RESPONSE) => (Vec::new(), true),
                Err(error) => return Err(error),
            };
            let overflow = chunk.len() as i64 > remaining_bytes;
            let chunk: Vec<u8> = chunk
                .into_iter()
                .take(remaining_bytes.max(0) as usize)
                .collect();
            if !chunk.is_empty() {
                arm_write_timeout(transport, deadline, previous_timeout)?;
                let mut frame = format!("{:X}\r\n", chunk.len()).into_bytes();
                frame.extend_from_slice(&chunk);
                frame.extend_from_slice(b"\r\n");
                write_handler(transport, &frame)?;
                remaining_bytes -= chunk.len() as i64;
            }
            if overflow {
                transport.set_close();
                log_failure("reason=overflow")?;
                return Ok(());
            }
            if terminal {
                transport.set_close();
                log_failure("reason=incomplete_read")?;
                return Ok(());
            }
            if chunk.is_empty() {
                break;
            }
        }
        arm_write_timeout(transport, deadline, previous_timeout)?;
        write_handler(transport, b"0\r\n\r\n")
    })();
    upstream::close_quietly(response);
    let _ = transport.set_timeout(previous_timeout);
    match outcome {
        Ok(()) => Ok(()),
        Err(error) if exchange::is_exchange_deadline(&error) => {
            if !committed && let Some(callback) = deadline_failure.as_mut() {
                return callback(error.class());
            }
            if committed {
                transport.set_close();
            }
            log_failure(&format!("exception={} ", error.class()))
        }
        Err(error) => {
            if committed {
                transport.set_close();
            }
            log_failure(&format!("exception={} ", error.class()))
        }
    }
}

#[cfg(test)]
mod tests;
