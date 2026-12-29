//! SSE relay with bounded pre-content recovery.

use std::cell::Cell;
use std::time::Duration;

use serde_json::Value;

use super::downstream::{
    self, DOWNSTREAM_DEADLINE, send_payload, send_stream_headers, write_handler,
};
use super::exchange;
use super::exchange_state::Exchange;
use super::sse::{self, StreamResult};
use super::transport::DownstreamTransport;
use super::{clock, encoded, operational_log, telemetry, upstream};
use crate::protocol::protocol;
use crate::runtime::errors;

struct RelayOutcome {
    pre_content_exhausted: bool,
    outcome_unknown: bool,
    attempts: i64,
    result: StreamResult,
    http_relayed: bool,
}

fn read_stream(
    transport: &dyn DownstreamTransport,
    stream: &Value,
    deadline: f64,
    hold: bool,
    headers_sent: &Cell<bool>,
) -> errors::Result<StreamResult> {
    let outcome = sse::read_one_stream(
        transport,
        stream,
        &mut |delivered, _data| {
            send_stream_headers(transport, delivered)?;
            headers_sent.set(true);
            Ok(())
        },
        Some(deadline),
        hold,
    );
    upstream::close_quietly(stream);
    outcome
}

fn is_client_closed(error: &errors::ProductError) -> bool {
    error.is_class(errors::CLIENT_CLOSED)
}

fn is_http_error(error: &errors::ProductError) -> bool {
    error.is_class(errors::UPSTREAM_HTTP)
}

fn log_reconnect_failed(request_id: i64, error: &errors::ProductError, path: &str) {
    operational_log::log(&format!(
        "req={request_id} event=sse_reconnect_failed exception={} path={}",
        error.class(),
        operational_log::safe_request_path(path),
    ));
}

fn degraded_error_body_unreadable(relay: &RelayContext<'_>, reason: &str) -> errors::Result<()> {
    telemetry::record_failure("upstream_error_body_unreadable");
    let body = protocol::error_payload(
        "Upstream error body could not be read safely; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_error_body_unreadable".to_string(),
        Some(reason.to_string()),
        None,
    )?;
    send_payload(relay.transport, 502, &body, "application/json", None, false)?;
    operational_log::log(&format!(
        "req={} event=sse_degraded_reopen_error_body_unreadable reason={reason} path={}",
        relay.request_id,
        operational_log::safe_request_path(relay.path),
    ));
    Ok(())
}

fn relay_degraded_http_error(
    relay: &mut RelayContext<'_>,
    error: &errors::ProductError,
) -> errors::Result<()> {
    let Some(response) = upstream::http_error_response(error) else {
        return degraded_error_body_unreadable(relay, "missing_response");
    };
    let read = upstream::read_body(
        &response,
        relay.deadline,
        downstream::MAX_RESPONSES_JSON_BYTES,
    );
    let parsed = read.and_then(|payload| {
        let code = encoded::get_attr(&response, "code")?;
        let status = encoded::as_int(&code).unwrap_or(0) as i64;
        let headers = encoded::get_attr(&response, "headers")?;
        Ok((status, headers, payload))
    });
    let (status, headers, payload) = match parsed {
        Ok(value) => value,
        Err(failure) => {
            upstream::close_quietly(&response);
            if exchange::is_exchange_deadline(&failure) || clock::monotonic() >= relay.deadline {
                return downstream::deadline_exceeded(relay.exchange, relay.transport);
            }
            let reason = if failure.is_class(upstream::RESPONSE_SIZE) {
                "response_too_large".to_string()
            } else {
                failure.class().to_string()
            };
            return degraded_error_body_unreadable(relay, &reason);
        }
    };
    upstream::close_quietly(&response);
    let classification = telemetry::classify_upstream_failure(status, &payload, "", false);
    telemetry::record_upstream_classification(&classification);
    downstream::relay_error(relay.transport, status, &headers, &payload)?;
    operational_log::log(&format!(
        "req={} event=sse_degraded_reopen_http_error status={status} bytes={} path={}",
        relay.request_id,
        payload.len(),
        operational_log::safe_request_path(relay.path),
    ));
    Ok(())
}

struct RelayContext<'a> {
    exchange: &'a mut Exchange,
    transport: &'a dyn DownstreamTransport,
    path: &'a str,
    request_id: i64,
    deadline: f64,
    used_input_variant: bool,
    reopen_enabled: bool,
    degrade_enabled: bool,
    degraded_in_stream: bool,
}

fn run(relay: &mut RelayContext<'_>, initial: &Value) -> errors::Result<RelayOutcome> {
    let headers_sent = Cell::new(false);
    let reopen_enabled = relay.reopen_enabled;
    let max_attempts: i64 = if reopen_enabled { 6 } else { 1 };
    let backoffs = [1.0, 2.0, 4.0, 6.0, 8.0];
    let mut result = read_stream(
        relay.transport,
        initial,
        relay.deadline,
        relay.degrade_enabled && reopen_enabled,
        &headers_sent,
    )?;
    let mut attempts_started: i64 = 1;
    let mut reopened_outcome_unknown = false;
    let mut http_relayed = false;
    for attempt in 0..max_attempts {
        let terminal = result.terminal.clone();
        let hold_refusal = relay.degrade_enabled && reopen_enabled;
        let defer = result.provider_bound_refusal && !result.wrote_downstream && hold_refusal;
        sse::record_stream_failure(&result, relay.request_id, relay.path, attempt + 1, defer)?;
        let mut action = "skip";
        let mut reopened: Option<Value> = None;
        let mut outcome_unknown = false;
        if result.provider_bound_refusal
            && !result.wrote_downstream
            && relay.degrade_enabled
            && reopen_enabled
        {
            operational_log::log(&format!(
                "req={} event=sse_upstream_failed code=invalid_encrypted_content committed=False attempt={} path={}",
                relay.request_id,
                attempt + 1,
                operational_log::safe_request_path(relay.path),
            ));
            if clock::monotonic() >= relay.deadline {
                result.detail = "deadline".to_string();
                action = "stop";
            } else {
                relay.degraded_in_stream =
                    exchange::apply_provider_bound_degradation(relay.exchange)?;
                if !relay.degraded_in_stream {
                    action = "stop";
                } else {
                    match exchange::exchange_upstream(relay.exchange, None, Some(relay.deadline)) {
                        Ok(stream) => {
                            if clock::monotonic() >= relay.deadline {
                                result.detail = "deadline".to_string();
                                upstream::close_quietly(&stream);
                                action = "stop";
                            } else {
                                action = "reopen";
                                reopened = Some(stream);
                            }
                        }
                        Err(error) => {
                            if is_http_error(&error) {
                                relay_degraded_http_error(relay, &error)?;
                                action = "http_relayed";
                            } else {
                                log_reconnect_failed(relay.request_id, &error, relay.path);
                                let deadline_hit = exchange::is_exchange_deadline(&error)
                                    || clock::monotonic() >= relay.deadline;
                                outcome_unknown =
                                    error.is_class(upstream::UPSTREAM_OUTCOME_UNKNOWN);
                                if deadline_hit {
                                    result.detail = "deadline".to_string();
                                }
                                action = "stop";
                            }
                        }
                    }
                }
            }
        }
        if action != "skip" {
            relay.degrade_enabled = false;
        }
        if action == "http_relayed" {
            http_relayed = true;
            attempts_started += 1;
            break;
        }
        if action == "reopen"
            && let Some(stream) = reopened
        {
            attempts_started += 1;
            result = read_stream(
                relay.transport,
                &stream,
                relay.deadline,
                false,
                &headers_sent,
            )?;
            continue;
        }
        if action == "stop" {
            if result.provider_bound_refusal && !result.wrote_downstream {
                attempts_started += 1;
            }
            reopened_outcome_unknown = outcome_unknown;
            break;
        }
        if result.wrote_downstream
            || terminal.as_deref() != Some("response.failed")
            || matches!(
                result.detail.as_str(),
                "projection_failed" | "deadline" | "buffer_limit"
            )
        {
            break;
        }
        let delay = backoffs[attempt.min(backoffs.len() as i64 - 1) as usize];
        if !reopen_enabled
            || attempt == max_attempts - 1
            || clock::monotonic() + delay >= relay.deadline
        {
            break;
        }
        telemetry::record_counter("streams_pre_content_reconnect_attempts", 1);
        operational_log::log(&format!(
            "req={} event=sse_pre_content_reconnect reason={} events={} attempt={}/{} path={}",
            relay.request_id,
            terminal.as_deref().unwrap_or(""),
            result.events,
            attempt + 1,
            max_attempts - 1,
            operational_log::safe_request_path(relay.path),
        ));
        std::thread::sleep(Duration::from_secs_f64(delay));
        if clock::monotonic() >= relay.deadline {
            break;
        }
        attempts_started += 1;
        match exchange::exchange_upstream(relay.exchange, None, Some(relay.deadline)) {
            Ok(stream) => {
                if clock::monotonic() >= relay.deadline {
                    result.detail = "deadline".to_string();
                    upstream::close_quietly(&stream);
                    break;
                }
                result = read_stream(
                    relay.transport,
                    &stream,
                    relay.deadline,
                    relay.degrade_enabled && reopen_enabled,
                    &headers_sent,
                )?;
            }
            Err(error) => {
                log_reconnect_failed(relay.request_id, &error, relay.path);
                let deadline_hit =
                    exchange::is_exchange_deadline(&error) || clock::monotonic() >= relay.deadline;
                let outcome = error.is_class(upstream::UPSTREAM_OUTCOME_UNKNOWN);
                if deadline_hit {
                    result.detail = "deadline".to_string();
                }
                reopened_outcome_unknown = outcome;
                break;
            }
        }
    }
    let sent = headers_sent.get();
    let pre_content_exhausted = !sent;
    let outcome_unknown = !sent
        && (reopened_outcome_unknown
            || (result.terminal.is_none()
                && !matches!(
                    result.detail.as_str(),
                    "projection_failed" | "deadline" | "buffer_limit"
                )));
    if sent {
        if result.terminal.is_some() {
            write_handler(relay.transport, b"0\r\n\r\n")?;
        } else {
            relay.transport.set_close();
        }
    }
    sse::record_stream_outcome(&result, pre_content_exhausted, outcome_unknown);
    let mut delivered =
        sent && !matches!(result.detail.as_str(), "projection_failed" | "buffer_limit");
    delivered = delivered
        && !(result.provider_bound_refusal
            && matches!(
                result.terminal.as_deref(),
                Some("error" | "response.failed")
            ));
    if delivered {
        exchange::input_variant_accepted(relay.exchange)?;
        exchange::provider_bound_accepted(relay.exchange)?;
    }
    let safe_path = operational_log::safe_request_path(relay.path);
    if let Some(terminal) = &result.terminal {
        let code = if terminal == "error" {
            format!(" code={}", result.error_code)
        } else {
            String::new()
        };
        operational_log::log(&format!(
            "req={} event=sse_terminal terminal={terminal} events={} path={safe_path}{code}",
            relay.request_id, result.events,
        ));
    } else {
        let label = result
            .error
            .as_ref()
            .map(|error| error.class().to_string())
            .unwrap_or_else(|| "none".to_string());
        operational_log::log(&format!(
            "req={} event=sse_end_without_terminal detail={} exception={label} reason={} events={} path={safe_path} last={}",
            relay.request_id,
            result.detail,
            result.failure_code,
            result.events,
            result.last_event_type,
        ));
    }
    Ok(RelayOutcome {
        pre_content_exhausted: pre_content_exhausted && !http_relayed,
        outcome_unknown,
        attempts: attempts_started,
        result,
        http_relayed,
    })
}

fn handle_outcome(relay: &mut RelayContext<'_>, outcome: RelayOutcome) -> errors::Result<()> {
    if outcome.http_relayed {
        return Ok(());
    }
    let stream = &outcome.result;
    if outcome.pre_content_exhausted
        && (stream.detail == "deadline" || clock::monotonic() >= relay.deadline)
    {
        downstream::deadline_exceeded(relay.exchange, relay.transport)?;
    } else if stream.detail == "projection_failed" {
        if outcome.pre_content_exhausted {
            let payload = protocol::error_payload(
                "Upstream stream could not be projected safely; retry the turn".to_string(),
                "upstream_unavailable".to_string(),
                "stream_projection_failed".to_string(),
                None,
                None,
            )?;
            send_payload(
                relay.transport,
                503,
                &payload,
                "application/json",
                Some("3"),
                false,
            )?;
        }
        exchange::exchange_log(relay.exchange, "sse_projection_failed", "")?;
    } else if stream.detail == "buffer_limit" {
        if outcome.pre_content_exhausted {
            let payload = protocol::error_payload(
                "Upstream stream exceeded its pending byte budget".to_string(),
                "upstream_unavailable".to_string(),
                "stream_buffer_limit".to_string(),
                None,
                None,
            )?;
            send_payload(
                relay.transport,
                503,
                &payload,
                "application/json",
                None,
                false,
            )?;
        }
        exchange::exchange_log(relay.exchange, "sse_buffer_limit", "")?;
    } else if outcome.outcome_unknown {
        if relay.used_input_variant {
            exchange::input_variant_exhausted(relay.exchange, "")?;
        }
        let reopened = stream.terminal.as_deref() == Some("response.failed");
        let reason = if reopened {
            "response_not_received"
        } else {
            "stream_ended_before_content"
        };
        downstream::outcome_unknown(
            relay.exchange,
            relay.transport,
            outcome.attempts,
            reason,
            "",
        )?;
    } else if outcome.pre_content_exhausted {
        if relay.used_input_variant {
            exchange::input_variant_exhausted(relay.exchange, "")?;
        }
        let payload = protocol::stream_pre_content_exhausted_payload(outcome.attempts)?;
        send_payload(
            relay.transport,
            503,
            &payload,
            "application/json",
            Some("3"),
            false,
        )?;
        exchange::exchange_log(
            relay.exchange,
            "sse_pre_content_exhausted",
            &format!("attempts={} ", outcome.attempts),
        )?;
    }
    Ok(())
}

fn guarded(
    exchange: &mut Exchange,
    response: &Value,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    let used_input_variant = exchange.used_input_variant_dialogue;
    let will_degrade = if !used_input_variant {
        exchange::prepare_provider_bound_degradation(exchange)?
    } else {
        false
    };
    let path_value = encoded::get_attr(&exchange.handler, "path")?;
    let path = encoded::str_text(&path_value).unwrap_or_default();
    let request_id = exchange.request_id;
    let deadline = exchange.deadline;
    let mut context = RelayContext {
        exchange,
        transport,
        path: &path,
        request_id,
        deadline,
        used_input_variant,
        reopen_enabled: !used_input_variant,
        degrade_enabled: will_degrade,
        degraded_in_stream: false,
    };
    let outcome = run(&mut context, response)?;
    handle_outcome(&mut context, outcome)
}

/// Relay one Responses SSE stream with bounded recovery.
pub fn relay_sse(
    exchange: &mut Exchange,
    response: Value,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    let used_input_variant = exchange.used_input_variant_dialogue;
    if !used_input_variant {
        let _ = exchange::prepare_provider_bound_degradation(exchange)?;
    }
    match guarded(exchange, &response, transport) {
        Ok(()) => Ok(()),
        Err(error) => {
            if is_client_closed(&error) {
                downstream::client_closed(exchange, transport)
            } else if error.is_class(DOWNSTREAM_DEADLINE) {
                transport.set_close();
                exchange::exchange_log(exchange, "downstream_write_deadline", "")
            } else {
                transport.set_close();
                exchange::exchange_log(
                    exchange,
                    "stream_handler_exception",
                    &format!("exception={} ", error.class()),
                )
            }
        }
    }
}
