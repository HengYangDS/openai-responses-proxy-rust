//! HTTP and transport failure handling for one upstream exchange.

use serde_json::Value;

use super::exchange::{
    INPUT_VARIANT_DIALOGUE_SLOTS, MAX_ATTEMPTS, PROVIDER_BOUND_DEGRADATION_SLOTS,
    RESPONSE_FAILED_DIALOGUE_SLOTS, backoff, exchange_log, exchange_pause, exchange_upstream,
};
use super::exchange_decision::{
    Action, AttemptOutcome, DecisionState, Decline, Disposition, decide,
};
use super::exchange_recovery::{
    accepted_recovery, exhaust_response_failed, input_variant_exhausted, recover_capacity,
    recover_input_variant, recover_provider_bound_degradation, recover_response_failed,
};
use super::exchange_state::Exchange;
use super::transport::DownstreamTransport;
use super::{cooldown, downstream, encoded, settings, telemetry, upstream};
use openai_responses_proxy_rust_protocol::protocol;
use openai_responses_proxy_rust_runtime::errors;

pub(crate) fn is_exchange_deadline(error: &errors::ProductError) -> bool {
    error.is_class(upstream::EXCHANGE_DEADLINE)
}

pub(super) fn is_http_error(error: &errors::ProductError) -> bool {
    error.is_class(errors::UPSTREAM_HTTP)
}

fn http_error(
    exchange: &mut Exchange,
    transport: &dyn DownstreamTransport,
    error: &errors::ProductError,
    attempt: i64,
) -> errors::Result<String> {
    let resolved = upstream::http_error_response(error)
        .unwrap_or_else(|| upstream::ResponseLease::new(Value::String(error.to_string())));
    let error = &resolved;
    let deadline = exchange.deadline;
    let code_value = encoded::get_attr(error, "code")?;
    let status_code = encoded::as_int(&code_value).unwrap_or(0) as i64;
    let headers = encoded::get_attr(error, "headers")?;
    let read = upstream::read_body(error, deadline, downstream::MAX_RESPONSES_JSON_BYTES);
    let payload = match read {
        Ok(payload) => payload,
        Err(failure) => {
            if is_exchange_deadline(&failure) {
                return Err(failure);
            }
            upstream::close_quietly(error);
            let reason = if failure.is_class(upstream::RESPONSE_SIZE) {
                "response_too_large".to_string()
            } else {
                failure.class().to_string()
            };
            telemetry::record_failure("upstream_error_body_unreadable");
            let body = protocol::error_payload(
                "Upstream error body could not be read safely; retry the turn".to_string(),
                "upstream_unavailable".to_string(),
                "upstream_error_body_unreadable".to_string(),
                Some(reason.clone()),
                None,
            )?;
            downstream::send_payload(transport, 502, &body, "application/json", None, false)?;
            exchange_log(
                exchange,
                "upstream_error_body_unreadable",
                &format!("upstream_status={status_code} reason={reason} "),
            )?;
            return Ok("terminal".to_string());
        }
    };
    upstream::close_quietly(error);
    let disposition = openai_responses_proxy_rust_protocol::recovery::retry_disposition(
        status_code,
        payload.clone(),
    );
    let rate_limited = status_code == 429;
    let exact = openai_responses_proxy_rust_protocol::recovery::is_exact_validation_error(
        status_code,
        payload.clone(),
    );
    let classification =
        telemetry::classify_upstream_failure(status_code, &payload, &disposition, exact);
    telemetry::record_upstream_classification(&classification);
    if rate_limited {
        let seconds = cooldown::retry_after_seconds(&headers, None)?;
        cooldown::remember_failure(
            &cooldown::rate_limit_key(&exchange.origin),
            1024,
            seconds,
            None,
        );
        telemetry::record_counter("provider_rate_limits", 1);
        exchange_log(
            exchange,
            "provider_rate_limit",
            &format!("cooldown_seconds={seconds} "),
        )?;
    }
    let mut state = DecisionState::of(exchange, attempt);
    let outcome = AttemptOutcome::Http {
        status_code,
        disposition: Disposition::from_code(&disposition),
        exact,
        provider_bound: classification == "provider_bound_encrypted_content",
    };
    loop {
        match decide(&state, outcome) {
            Action::ProviderBound => {
                if recover_provider_bound_degradation(exchange)? {
                    return Ok("retry".to_string());
                }
                state.decline(Decline::ProviderBound);
            }
            Action::CapacityRejected => {
                telemetry::record_counter("input_capacity_recovery_rejected", 1);
                telemetry::record_failure("input_capacity_recovery_rejected");
                exchange_log(
                    exchange,
                    "input_capacity_recovery_rejected",
                    &format!("upstream_status={status_code} "),
                )?;
                downstream::relay_error(
                    transport,
                    exchange.deadline,
                    status_code,
                    &headers,
                    &payload,
                )?;
                return Ok("terminal".to_string());
            }
            Action::Capacity => {
                if recover_capacity(exchange)? {
                    return Ok("retry".to_string());
                }
                telemetry::record_failure("input_capacity_recovery_declined");
                downstream::relay_error(
                    transport,
                    exchange.deadline,
                    status_code,
                    &headers,
                    &payload,
                )?;
                return Ok("terminal".to_string());
            }
            Action::InputVariantExhausted => {
                input_variant_exhausted(exchange, &format!("upstream_status={status_code} "))?;
                downstream::relay_error(
                    transport,
                    exchange.deadline,
                    status_code,
                    &headers,
                    &payload,
                )?;
                return Ok("terminal".to_string());
            }
            Action::InputVariant => {
                if recover_input_variant(exchange)? {
                    return Ok("retry".to_string());
                }
                state.decline(Decline::InputVariant);
            }
            Action::ResponseFailed => {
                if recover_response_failed(exchange, status_code, &disposition)? {
                    return Ok("retry".to_string());
                }
                state.decline(Decline::ResponseFailed);
            }
            Action::ResponseFailedExhausted => {
                exhaust_response_failed(exchange, transport)?;
                return Ok("terminal".to_string());
            }
            Action::Retry { backoff_index } => {
                let retry_ceiling = MAX_ATTEMPTS - 1;
                let delay = backoff(backoff_index);
                exchange_log(
                    exchange,
                    "upstream_retry",
                    &format!(
                        "status={status_code} disposition={disposition} attempt={}/{} delay_seconds={delay} ",
                        backoff_index + 1,
                        retry_ceiling,
                    ),
                )?;
                exchange_pause(exchange, delay)?;
                return Ok("retry".to_string());
            }
            Action::HttpTerminal => {
                if status_code == 503 {
                    let seconds = cooldown::retry_after_seconds(&headers, None)?;
                    cooldown::remember_failure(
                        &cooldown::unavailable_key(&exchange.origin),
                        1024,
                        seconds,
                        None,
                    );
                    exchange_log(
                        exchange,
                        "provider_unavailable_cooldown_started",
                        &format!("seconds={seconds} "),
                    )?;
                }
                downstream::relay_error(
                    transport,
                    exchange.deadline,
                    status_code,
                    &headers,
                    &payload,
                )?;
                telemetry::record_failure(&classification);
                exchange_log(
                    exchange,
                    "upstream_http_terminal",
                    &format!(
                        "status={status_code} response_bytes={} attempts={} ",
                        payload.len(),
                        attempt + 1,
                    ),
                )?;
                return Ok("terminal".to_string());
            }
            Action::OutcomeUnknown
            | Action::RecoveryTransportError
            | Action::TransportExhausted => {
                unreachable!("transport decision in http handling")
            }
        }
    }
}

fn transport_error(
    exchange: &mut Exchange,
    transport: &dyn DownstreamTransport,
    error: &errors::ProductError,
    attempt: i64,
) -> errors::Result<String> {
    let state = DecisionState::of(exchange, attempt);
    let outcome = AttemptOutcome::Transport {
        outcome_unknown: error.is_class(upstream::UPSTREAM_OUTCOME_UNKNOWN),
    };
    match decide(&state, outcome) {
        Action::OutcomeUnknown => {
            let detail = format!("exception={} ", error.class());
            if exchange.used_input_variant_dialogue {
                input_variant_exhausted(exchange, &detail)?;
            }
            downstream::outcome_unknown(
                exchange,
                transport,
                attempt + 1,
                "response_not_received",
                &detail,
            )?;
            Ok("terminal".to_string())
        }
        Action::RecoveryTransportError => {
            let capacity = exchange.used_capacity_recovery;
            let kind = if capacity {
                "capacity"
            } else {
                "input-variant"
            };
            let code = if capacity {
                "input_capacity_recovery_transport_error"
            } else {
                "input_variant_recovery_transport_error"
            };
            let context = format!("exception={}", error.class());
            if capacity {
                telemetry::record_failure(code);
            } else {
                input_variant_exhausted(exchange, &format!("{context} "))?;
            }
            let body = protocol::error_payload(
                format!("Upstream {kind} recovery transport failed; retry the turn"),
                "upstream_unavailable".to_string(),
                code.to_string(),
                None,
                None,
            )?;
            downstream::send_payload(transport, 502, &body, "application/json", None, false)?;
            if capacity {
                exchange_log(exchange, code, &format!("{context} "))?;
            }
            Ok("terminal".to_string())
        }
        Action::Retry { backoff_index } => {
            exchange_log(
                exchange,
                "upstream_transport_retry",
                &format!(
                    "attempt={}/{} exception={} ",
                    backoff_index + 1,
                    MAX_ATTEMPTS - 1,
                    error.class(),
                ),
            )?;
            exchange_pause(exchange, backoff(backoff_index))?;
            Ok("retry".to_string())
        }
        Action::TransportExhausted => {
            transport_exhausted(
                exchange,
                transport,
                &format!("exception={} ", error.class()),
            )?;
            Ok("terminal".to_string())
        }
        _ => unreachable!("http decision in transport handling"),
    }
}

fn transport_exhausted(
    exchange: &mut Exchange,
    transport: &dyn DownstreamTransport,
    detail: &str,
) -> errors::Result<()> {
    telemetry::record_failure("upstream_transport_error");
    let body = protocol::error_payload(
        "Upstream transport failed after bounded retries; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_transport_error".to_string(),
        None,
        None,
    )?;
    downstream::send_payload(transport, 502, &body, "application/json", None, false)?;
    exchange_log(exchange, "upstream_transport_exhausted", detail)
}

/// Open an upstream response or emit the bounded terminal error.
pub(crate) fn open_upstream(
    exchange: &mut Exchange,
    transport: &dyn DownstreamTransport,
) -> errors::Result<Option<upstream::ResponseLease>> {
    let total = MAX_ATTEMPTS
        + settings::response_failed_max_stages()
        + RESPONSE_FAILED_DIALOGUE_SLOTS
        + INPUT_VARIANT_DIALOGUE_SLOTS
        + PROVIDER_BOUND_DEGRADATION_SLOTS;
    let outcome = (|| -> errors::Result<Option<upstream::ResponseLease>> {
        for attempt in 0..total {
            let response = match exchange_upstream(exchange, None, None) {
                Ok(response) => response,
                Err(error) => {
                    if is_http_error(&error) {
                        if http_error(exchange, transport, &error, attempt)? == "retry" {
                            continue;
                        }
                        return Ok(None);
                    }
                    if is_exchange_deadline(&error) {
                        return Err(error);
                    }
                    if transport_error(exchange, transport, &error, attempt)? == "retry" {
                        continue;
                    }
                    return Ok(None);
                }
            };
            accepted_recovery(exchange)?;
            return Ok(Some(response));
        }
        transport_exhausted(exchange, transport, "exception=none ")?;
        Ok(None)
    })();
    match outcome {
        Err(error) if is_exchange_deadline(&error) => {
            downstream::deadline_exceeded(exchange, transport)?;
            Ok(None)
        }
        other => other,
    }
}
