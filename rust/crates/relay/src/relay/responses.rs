//! Responses request admission and transport orchestration.

use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use super::addressing;
use super::downstream;
use super::exchange;
use super::exchange_state::{ExchangeRequest, build_exchange};
use super::operational_log::{self, Throttle};
use super::responses_exchange::relay_catalog;
use super::transport::DownstreamTransport;
use super::{admission, cooldown, encoded, settings, telemetry, upstream};
use openai_responses_proxy_rust_protocol::protocol;
use openai_responses_proxy_rust_protocol::replay::projection as replay_request;
use openai_responses_proxy_rust_runtime::errors;

fn refusal_throttle() -> &'static Throttle {
    static THROTTLE: OnceLock<Throttle> = OnceLock::new();
    THROTTLE.get_or_init(|| Throttle::new(settings::LOCAL_CLIENT_REFUSAL_LOG_SECONDS))
}

fn cooldown_active(
    handler: &Value,
    transport: &dyn DownstreamTransport,
    request_id: i64,
    target: &addressing::Target,
) -> errors::Result<bool> {
    let remaining = cooldown::remaining(&cooldown::unavailable_key(&target.origin), None);
    if encoded::as_float(&remaining).unwrap_or(0.0) > 0.0 {
        let seconds = ((encoded::as_float(&remaining).unwrap_or(0.0) + 0.999) as i64).max(1);
        telemetry::record_counter("provider_unavailable_cooldown_hits", 1);
        telemetry::record_failure("provider_unavailable_cooldown");
        let payload = protocol::error_payload(
            "provider is temporarily unavailable; retry the turn shortly".to_string(),
            "server_busy".to_string(),
            "provider_unavailable_cooldown".to_string(),
            None,
            None,
        )?;
        downstream::send_payload(
            transport,
            503,
            &payload,
            "application/json",
            Some(&seconds.to_string()),
            true,
        )?;
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=provider_unavailable_cooldown upstream={} remaining_seconds={seconds} path={}",
            target.origin,
            operational_log::safe_request_path(&path),
        ));
        return Ok(true);
    }
    let remaining = cooldown::remaining(&cooldown::rate_limit_key(&target.origin), None);
    if encoded::as_float(&remaining).unwrap_or(0.0) <= 0.0 {
        return Ok(false);
    }
    let seconds = ((encoded::as_float(&remaining).unwrap_or(0.0) + 0.999) as i64).max(1);
    telemetry::record_counter("provider_rate_limit_cooldown_hits", 1);
    telemetry::record_failure("provider_rate_limit_cooldown");
    let payload = protocol::error_payload(
        "provider rate limit cooldown is active; retry the turn shortly".to_string(),
        "rate_limit_error".to_string(),
        "provider_rate_limit_cooldown".to_string(),
        None,
        None,
    )?;
    downstream::send_payload(
        transport,
        429,
        &payload,
        "application/json",
        Some(&seconds.to_string()),
        true,
    )?;
    let path = handler_path(handler)?;
    operational_log::log(&format!(
        "req={request_id} event=provider_rate_limit_cooldown upstream={} remaining_seconds={seconds} path={}",
        target.origin,
        operational_log::safe_request_path(&path),
    ));
    Ok(true)
}

pub(super) fn handler_path(handler: &Value) -> errors::Result<String> {
    let path = encoded::get_attr(handler, "path")?;
    Ok(encoded::str_text(&path).unwrap_or_default())
}

fn send_refusal(
    transport: &dyn DownstreamTransport,
    status: i64,
    code: &str,
    message: &str,
) -> errors::Result<()> {
    telemetry::record_counter(code, 1);
    let payload = protocol::error_payload(
        message.to_string(),
        "invalid_request_error".to_string(),
        code.to_string(),
        None,
        None,
    )?;
    downstream::send_payload(transport, status, &payload, "application/json", None, true)
}

fn refuse_route(
    handler: &Value,
    transport: &dyn DownstreamTransport,
    request_id: i64,
    code: &str,
    message: &str,
    detail: &str,
) -> errors::Result<()> {
    telemetry::record_failure(code);
    send_refusal(transport, 404, code, message)?;
    let path = handler_path(handler)?;
    operational_log::log(&format!(
        "req={request_id} event={code} {detail}path={}",
        operational_log::safe_request_path(&path),
    ));
    Ok(())
}

fn refuse_non_local(
    handler: &Value,
    transport: &dyn DownstreamTransport,
    request_id: i64,
) -> errors::Result<()> {
    let code = "local_client_required";
    let refused = refusal_throttle().admit();
    send_refusal(
        transport,
        403,
        code,
        "data requests are available only to a local native client",
    )?;
    if refused != 0 {
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event={code} refused={refused} path={}",
            operational_log::safe_request_path(&path),
        ));
    }
    Ok(())
}

fn request_headers(handler: &Value) -> errors::Result<Value> {
    let headers = encoded::get_attr(handler, "headers")?;
    let fields = downstream::end_to_end_fields(&headers)?;
    let mut map = Map::new();
    for field in fields {
        let pair = field.get("$tuple").and_then(Value::as_array);
        if let Some([name, value]) = pair.map(Vec::as_slice)
            && let Some(key) = encoded::str_text(name)
        {
            map.insert(key, value.clone());
        }
    }
    map.insert("Accept-Encoding".to_string(), json!("identity"));
    Ok(Value::Object(map))
}

fn request_header_values(transport: &dyn DownstreamTransport, name: &str) -> Vec<Value> {
    transport
        .header_values(name)
        .into_iter()
        .map(Value::String)
        .collect()
}

fn read_responses_body(
    transport: &dyn DownstreamTransport,
) -> errors::Result<(Option<Vec<u8>>, String)> {
    if !request_header_values(transport, "Transfer-Encoding").is_empty() {
        return Ok((None, "unsupported_transfer_encoding".to_string()));
    }
    let lengths = request_header_values(transport, "Content-Length");
    if lengths.is_empty() {
        return Ok((None, "missing_content_length".to_string()));
    }
    if lengths.len() != 1 {
        return Ok((None, "ambiguous_content_length".to_string()));
    }
    let value = lengths
        .first()
        .and_then(encoded::str_text)
        .map(|s| encoded::strip_space(&s))
        .unwrap_or_default();
    if !value.is_ascii() || !value.chars().all(|c| c.is_ascii_digit()) {
        return Ok((None, "invalid_content_length".to_string()));
    }
    let Ok(length) = value.parse::<i128>() else {
        return Ok((None, "invalid_content_length".to_string()));
    };
    if length > i128::from(settings::request_body_max_bytes()) {
        return Ok((None, "request_body_too_large".to_string()));
    }
    Ok(admission::read_bounded_body(
        transport,
        length as i64,
        settings::request_body_timeout().get(),
    ))
}

/// Relay one data request from a native local client.
pub(crate) fn relay(
    handler: &mut Value,
    transport: &dyn DownstreamTransport,
    method: &str,
) -> errors::Result<()> {
    let request_id = admission::next_request_id();
    let client_address = encoded::get_attr(handler, "client_address")?;
    let first = match &client_address {
        Value::Array(items) => items
            .first()
            .cloned()
            .ok_or_else(|| errors::labelled(errors::INDEX_OUT_OF_RANGE, "index out of range"))?,
        Value::Object(map) if map.len() == 1 && map.contains_key("$tuple") => map
            .get("$tuple")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .cloned()
            .ok_or_else(|| {
                errors::labelled(errors::INDEX_OUT_OF_RANGE, "tuple index out of range")
            })?,
        other => {
            return Err(errors::labelled(
                errors::INVALID_TYPE,
                &format!(
                    "value of type '{}' does not support indexing",
                    encoded::type_name(other)
                ),
            ));
        }
    };
    let address = encoded::str_text(&first).unwrap_or_default();
    let request_headers_value = encoded::get_attr(handler, "headers")?;
    if !admission::is_local_client(&address, &request_headers_value)? {
        refuse_non_local(handler, transport, request_id)?;
        return Ok(());
    }
    let path = handler_path(handler)?;
    let Some(target) = addressing::resolve(&path) else {
        refuse_route(
            handler,
            transport,
            request_id,
            "upstream_route_invalid",
            "request path does not name an upstream Responses or model-catalog target",
            "",
        )?;
        return Ok(());
    };
    let is_responses = method == "POST" && target.resource == "responses";
    let is_catalog = method == "GET" && target.resource == "models";
    if !(is_responses || is_catalog) {
        refuse_route(
            handler,
            transport,
            request_id,
            "upstream_route_method_not_allowed",
            "request method is not supported for the named upstream resource",
            &format!("method={method} "),
        )?;
        return Ok(());
    }
    let headers = request_headers(handler)?;
    if is_catalog {
        return relay_catalog(handler, transport, request_id, &target, &headers);
    }
    if cooldown_active(handler, transport, request_id, &target)? {
        return Ok(());
    }
    let (body, framing_reason) = read_responses_body(transport)?;
    let Some(body) = body else {
        let (status, code) = match framing_reason.as_str() {
            "request_body_too_large" => (413, "request_body_rejected"),
            "request_body_timeout" => (408, "request_body_rejected"),
            "request_body_unreadable" => (400, "request_body_rejected"),
            _ => (400, "request_framing_rejected"),
        };
        telemetry::record_counter(code, 1);
        telemetry::record_failure(code);
        let logged_path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event={code} upstream={} reason={framing_reason} path={}",
            target.origin,
            operational_log::safe_request_path(&logged_path),
        ));
        let payload = protocol::error_payload(
            "Responses request body admission failed".to_string(),
            "invalid_request_error".to_string(),
            code.to_string(),
            Some(framing_reason),
            None,
        )?;
        downstream::send_payload(transport, status, &payload, "application/json", None, true)?;
        return Ok(());
    };
    let projection = replay_request::sanitize_responses_body(&body, false);
    let note = projection.diagnostic();
    telemetry::record_sanitization(&telemetry::SanitizationMetrics {
        reasoning_items: projection.metrics.reasoning_items,
        encrypted_blocks: projection.metrics.encrypted_blocks,
        local_image_items: projection.metrics.local_image_items,
    });
    let Some(projected) = projection.body else {
        let reason = projection
            .reason
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let (status, code, message) = if reason == "request_expansion_limit" {
            (
                413,
                "request_expansion_rejected",
                "Responses request JSON expands beyond the accepted size limit",
            )
        } else {
            (
                400,
                "provider_portable_projection_rejected",
                "Responses replay contains an unproved provider-portable structure",
            )
        };
        telemetry::record_counter(code, 1);
        telemetry::record_failure(code);
        let payload = protocol::error_payload(
            message.to_string(),
            "invalid_request_error".to_string(),
            code.to_string(),
            Some(reason.clone()),
            None,
        )?;
        downstream::send_payload(transport, status, &payload, "application/json", None, false)?;
        let logged_path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event={code} upstream={} reason={reason} path={}",
            target.origin,
            operational_log::safe_request_path(&logged_path),
        ));
        return Ok(());
    };
    let body = projected;
    let logged_path = operational_log::safe_request_path(&handler_path(handler)?);
    if body.len() >= settings::LARGE_REQUEST_BYTES {
        operational_log::log(&format!(
            "req={request_id} event=large_request upstream={} bytes={} path={logged_path}",
            target.origin,
            body.len(),
        ));
    }
    operational_log::log(&format!(
        "req={request_id} event=request_sanitized upstream={} method={method} {note} path={logged_path}",
        target.origin,
    ));
    telemetry::record_counter("responses_received", 1);
    let mut exchange_value = build_exchange(ExchangeRequest {
        handler,
        method,
        request_id,
        body,
        target: &target,
        headers: &headers,
        input_dependencies: projection.input_dependencies.clone(),
        prompt_cache_key_removed: projection.prompt_cache_key_removed,
    });
    let admission = admission::admit_response();
    exchange::exchange_log(
        &exchange_value,
        "responses_admitted",
        &format!("active={} ", admission.active()),
    )?;
    let outcome = (|| -> errors::Result<()> {
        let Some(response) = exchange::open_upstream(&mut exchange_value, transport)? else {
            return Ok(());
        };
        let response_headers = encoded::get_attr(&response, "headers")?;
        let content_value = upstream::header_value(&response_headers, "Content-Type", "")?;
        let content_type = encoded::str_text(&content_value)
            .ok_or_else(|| encoded::attr_error(&content_value, "lower"))?;
        if content_type.to_lowercase().contains("text/event-stream") {
            super::relay_stream::relay_sse(&mut exchange_value, &response, transport)
        } else {
            downstream::relay_responses_json(&exchange_value, &response, transport)
        }
    })();
    let result = match outcome {
        Ok(()) => Ok(()),
        Err(error) if error.is_class(downstream::DOWNSTREAM_DEADLINE) => {
            transport.set_close();
            exchange::exchange_log(&exchange_value, "downstream_write_deadline", "")
        }
        Err(error) if error.is_class(errors::CLIENT_CLOSED) => {
            downstream::client_closed(&exchange_value, transport)
        }
        Err(error) => {
            let _ = exchange::exchange_log(
                &exchange_value,
                "responses_handler_exception",
                &format!("exception={} ", error.class()),
            );
            Err(error)
        }
    };
    let active_now = admission.release();
    let _ = exchange::exchange_log(
        &exchange_value,
        "responses_released",
        &format!("active={active_now} "),
    );
    result
}
