//! HTTP and transport failure handling for one upstream exchange.

use serde_json::Value;

use super::exchange::{
    INPUT_VARIANT_DIALOGUE_SLOTS, MAX_ATTEMPTS, PROVIDER_BOUND_DEGRADATION_SLOTS,
    RESPONSE_FAILED_DIALOGUE_SLOTS, attr, attr_f64, attr_truthy, backoff, exchange_log,
    exchange_pause, exchange_upstream,
};
use super::exchange_recovery::{
    accepted_recovery, exhaust_response_failed, input_variant_exhausted, recover_capacity,
    recover_input_variant, recover_provider_bound_degradation, recover_response_failed,
};
use super::{cooldown, downstream, encoded, settings, telemetry, upstream};
use crate::protocol::protocol as live_response;
use crate::runtime::errors;

pub fn is_exchange_deadline(error: &errors::ProductError) -> bool {
    error.is_class(upstream::EXCHANGE_DEADLINE)
}

pub(super) fn is_http_error(error: &errors::ProductError) -> bool {
    error.is_class(errors::UPSTREAM_HTTP)
}

fn http_error(exchange: &mut Value, error: &Value, attempt: i64) -> errors::Result<String> {
    let resolved;
    let error = match error {
        Value::String(text) => {
            let parsed = errors::ProductError::parse(text);
            if !is_http_error(&parsed) {
                return Err(errors::plain("not an upstream HTTP error"));
            }
            resolved = upstream::http_error_response(&parsed).unwrap_or_else(|| error.clone());
            &resolved
        }
        other => other,
    };
    let deadline = attr_f64(exchange, "deadline")?;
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
            let reason = if failure.is_class(upstream::RESPONSE_SIZE) {
                "response_too_large".to_string()
            } else {
                failure.class().to_string()
            };
            telemetry::record_failure("upstream_error_body_unreadable");
            let handler = attr(exchange, "handler")?;
            let body = live_response::error_payload(
                "Upstream error body could not be read safely; retry the turn".to_string(),
                "upstream_unavailable".to_string(),
                "upstream_error_body_unreadable".to_string(),
                Some(reason.clone()),
                None,
            )?;
            downstream::send_payload(&handler, 502, &body, "application/json", None, false)?;
            exchange_log(
                exchange,
                "upstream_error_body_unreadable",
                &format!("upstream_status={status_code} reason={reason} "),
            )?;
            return Ok("terminal".to_string());
        }
    };
    upstream::close_quietly(error);
    let disposition = crate::protocol::recovery::retry_disposition(status_code, payload.clone())?;
    let rate_limited = status_code == 429;
    let exact = crate::protocol::recovery::is_exact_validation_error(status_code, payload.clone())?;
    let classification =
        telemetry::classify_upstream_failure(status_code, &payload, &disposition, exact);
    telemetry::record_upstream_classification(&classification);
    let target = attr(exchange, "target")?;
    let origin = encoded::str_text(&encoded::get_attr(&target, "origin")?).unwrap_or_default();
    if rate_limited {
        let seconds = cooldown::retry_after_seconds(&headers, None)?;
        cooldown::remember_failure(&cooldown::rate_limit_key(&origin), 1024, seconds, None);
        telemetry::record_counter("provider_rate_limits", 1);
        exchange_log(
            exchange,
            "provider_rate_limit",
            &format!("cooldown_seconds={seconds} "),
        )?;
    }
    let used_variant = attr_truthy(exchange, "used_input_variant_dialogue")?;
    if classification == "provider_bound_encrypted_content"
        && !used_variant
        && recover_provider_bound_degradation(exchange)?
    {
        return Ok("retry".to_string());
    }
    let handler = attr(exchange, "handler")?;
    if attr_truthy(exchange, "used_capacity_recovery")? {
        telemetry::record_counter("input_capacity_recovery_rejected", 1);
        telemetry::record_failure("input_capacity_recovery_rejected");
        exchange_log(
            exchange,
            "input_capacity_recovery_rejected",
            &format!("upstream_status={status_code} "),
        )?;
        downstream::relay_error(&handler, status_code, &headers, &payload)?;
        return Ok("terminal".to_string());
    }
    if disposition == "capacity" {
        if recover_capacity(exchange)? {
            return Ok("retry".to_string());
        }
        telemetry::record_failure("input_capacity_recovery_declined");
        downstream::relay_error(&handler, status_code, &headers, &payload)?;
        return Ok("terminal".to_string());
    }
    if attr_truthy(exchange, "used_input_variant_dialogue")? {
        input_variant_exhausted(exchange, &format!("upstream_status={status_code} "))?;
        downstream::relay_error(&handler, status_code, &headers, &payload)?;
        return Ok("terminal".to_string());
    }
    if exact && recover_input_variant(exchange)? {
        return Ok("retry".to_string());
    }
    if recover_response_failed(exchange, status_code, &disposition)? {
        return Ok("retry".to_string());
    }
    if status_code == 400 && disposition == "full" {
        exhaust_response_failed(exchange)?;
        return Ok("terminal".to_string());
    }
    let retry_ceiling = MAX_ATTEMPTS - 1;
    let stages = encoded::as_int(&attr(exchange, "response_failed_stages")?).unwrap_or(0) as i64;
    let transient_retries_used = attempt - stages;
    let retryable = !disposition.is_empty() && status_code != 400;
    if retryable && transient_retries_used < retry_ceiling {
        let delay = backoff(transient_retries_used);
        exchange_log(
            exchange,
            "upstream_retry",
            &format!(
                "status={status_code} disposition={disposition} attempt={}/{} delay_seconds={delay} ",
                transient_retries_used + 1,
                retry_ceiling,
            ),
        )?;
        exchange_pause(exchange, delay)?;
        return Ok("retry".to_string());
    }
    if status_code == 503 {
        let seconds = cooldown::retry_after_seconds(&headers, None)?;
        cooldown::remember_failure(&cooldown::unavailable_key(&origin), 1024, seconds, None);
        exchange_log(
            exchange,
            "provider_unavailable_cooldown_started",
            &format!("seconds={seconds} "),
        )?;
    }
    downstream::relay_error(&handler, status_code, &headers, &payload)?;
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
    Ok("terminal".to_string())
}

fn transport_error(
    exchange: &mut Value,
    error: &errors::ProductError,
    attempt: i64,
) -> errors::Result<String> {
    if error.is_class(upstream::UPSTREAM_OUTCOME_UNKNOWN) {
        let detail = format!("exception={} ", error.class());
        if attr_truthy(exchange, "used_input_variant_dialogue")? {
            input_variant_exhausted(exchange, &detail)?;
        }
        downstream::outcome_unknown(exchange, attempt + 1, "response_not_received", &detail)?;
        return Ok("terminal".to_string());
    }
    let capacity = attr_truthy(exchange, "used_capacity_recovery")?;
    if capacity || attr_truthy(exchange, "used_input_variant_dialogue")? {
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
        let handler = attr(exchange, "handler")?;
        let body = live_response::error_payload(
            format!("Upstream {kind} recovery transport failed; retry the turn"),
            "upstream_unavailable".to_string(),
            code.to_string(),
            None,
            None,
        )?;
        downstream::send_payload(&handler, 502, &body, "application/json", None, false)?;
        if capacity {
            exchange_log(exchange, code, &format!("{context} "))?;
        }
        return Ok("terminal".to_string());
    }
    let stages = encoded::as_int(&attr(exchange, "response_failed_stages")?).unwrap_or(0) as i64;
    let transient_retries_used = attempt - stages;
    if transient_retries_used < MAX_ATTEMPTS - 1 {
        exchange_log(
            exchange,
            "upstream_transport_retry",
            &format!(
                "attempt={}/{} exception={} ",
                transient_retries_used + 1,
                MAX_ATTEMPTS - 1,
                error.class(),
            ),
        )?;
        exchange_pause(exchange, backoff(transient_retries_used))?;
        return Ok("retry".to_string());
    }
    transport_exhausted(exchange, &format!("exception={} ", error.class()))?;
    Ok("terminal".to_string())
}

fn transport_exhausted(exchange: &mut Value, detail: &str) -> errors::Result<()> {
    telemetry::record_failure("upstream_transport_error");
    let handler = attr(exchange, "handler")?;
    let body = live_response::error_payload(
        "Upstream transport failed after bounded retries; retry the turn".to_string(),
        "upstream_unavailable".to_string(),
        "upstream_transport_error".to_string(),
        None,
        None,
    )?;
    downstream::send_payload(&handler, 502, &body, "application/json", None, false)?;
    exchange_log(exchange, "upstream_transport_exhausted", detail)
}

/// `open_upstream(exchange)`: open an upstream response or emit the bounded terminal error.
pub fn open_upstream(mut exchange: Value) -> errors::Result<Option<Value>> {
    let total = MAX_ATTEMPTS
        + settings::response_failed_max_stages()
        + RESPONSE_FAILED_DIALOGUE_SLOTS
        + INPUT_VARIANT_DIALOGUE_SLOTS
        + PROVIDER_BOUND_DEGRADATION_SLOTS;
    let outcome = (|| -> errors::Result<Option<Value>> {
        for attempt in 0..total {
            let response = match exchange_upstream(&exchange, None, None) {
                Ok(response) => response,
                Err(error) => {
                    if is_http_error(&error) {
                        let error_value = Value::String(error.to_string());
                        if http_error(&mut exchange, &error_value, attempt)? == "retry" {
                            continue;
                        }
                        return Ok(None);
                    }
                    if is_exchange_deadline(&error) {
                        return Err(error);
                    }
                    if transport_error(&mut exchange, &error, attempt)? == "retry" {
                        continue;
                    }
                    return Ok(None);
                }
            };
            accepted_recovery(&exchange)?;
            return Ok(Some(response));
        }
        transport_exhausted(&mut exchange, "exception=none ")?;
        Ok(None)
    })();
    match outcome {
        Err(error) if is_exchange_deadline(&error) => {
            downstream::deadline_exceeded(&exchange)?;
            Ok(None)
        }
        other => other,
    }
}
