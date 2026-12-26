//! Exchange construction and catalog relay helpers for the Responses relay.

use crate::runtime::errors;
use serde_json::{Map, Value, json};

use super::addressing;
use super::downstream;
use super::exchange;
use super::operational_log;
use super::responses::handler_path;
use super::{encoded, settings, telemetry};

pub(super) fn relay_catalog(
    handler: &Value,
    request_id: i64,
    target: &addressing::Target,
    headers: &Value,
) -> errors::Result<()> {
    let deadline = super::clock::monotonic() + settings::catalog_timeout();
    let response = match exchange::open_readonly(&target.url, "GET", headers, deadline) {
        Ok(response) => response,
        Err(error) => {
            let expired =
                exchange::is_exchange_deadline(&error) || super::clock::monotonic() >= deadline;
            let (code, status) = if expired {
                ("catalog_deadline_exceeded", 504)
            } else {
                ("catalog_transport_error", 502)
            };
            telemetry::record_failure(code);
            let mut handler_copy = handler.clone();
            downstream::send_catalog_failure(
                &mut handler_copy,
                status,
                code,
                settings::catalog_timeout(),
            )?;
            let path = handler_path(handler)?;
            operational_log::log(&format!(
                "req={request_id} event={code} upstream={} exception={} path={}",
                target.origin,
                error.class(),
                operational_log::safe_request_path(&path),
            ));
            return Ok(());
        }
    };
    let status = encoded::get_attr(&response, "status")
        .ok()
        .and_then(|v| encoded::as_int(&v))
        .unwrap_or(0);
    if status >= 400 {
        telemetry::record_failure(&format!("catalog_http_{status}"));
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_http_terminal upstream={} status={status} path={}",
            target.origin,
            operational_log::safe_request_path(&path),
        ));
    }
    let mut log_failure = |detail: &str| -> errors::Result<()> {
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_body_failed upstream={} {detail} path={}",
            target.origin,
            operational_log::safe_request_path(&path),
        ));
        Ok(())
    };
    let mut deadline_failure = |error: &str| -> errors::Result<()> {
        telemetry::record_failure("catalog_deadline_exceeded");
        let mut handler_copy = handler.clone();
        downstream::send_catalog_failure(
            &mut handler_copy,
            504,
            "catalog_deadline_exceeded",
            settings::catalog_timeout(),
        )?;
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_deadline_exceeded upstream={} exception={} path={}",
            target.origin,
            error,
            operational_log::safe_request_path(&path),
        ));
        Ok(())
    };
    downstream::relay_readonly_body(
        handler,
        &response,
        deadline,
        settings::catalog_max_bytes(),
        &mut log_failure,
        Some(&mut deadline_failure),
    )
}

pub(super) struct ExchangeRequest<'a> {
    pub handler: &'a Value,
    pub method: &'a str,
    pub request_id: i64,
    pub body: Vec<u8>,
    pub target: &'a addressing::Target,
    pub headers: &'a Value,
    pub input_dependencies: Value,
    pub prompt_cache_key_removed: bool,
}

pub(super) fn build_exchange(request: ExchangeRequest<'_>) -> Value {
    let ExchangeRequest {
        handler,
        method,
        request_id,
        body,
        target,
        headers,
        input_dependencies,
        prompt_cache_key_removed,
    } = request;
    let deadline = super::clock::monotonic() + settings::upstream_timeout();
    let mut attrs = Map::new();
    attrs.insert("handler".to_string(), handler.clone());
    attrs.insert("method".to_string(), json!(method));
    attrs.insert("request_id".to_string(), json!(request_id));
    attrs.insert("body".to_string(), json!({"$bytes": body}));
    attrs.insert("url".to_string(), json!(target.url));
    attrs.insert("headers".to_string(), headers.clone());
    attrs.insert("attempt_body".to_string(), json!({"$bytes": body}));
    attrs.insert(
        "target".to_string(),
        json!({"$object": "Target", "attrs": {
            "origin": target.origin,
            "resource": target.resource,
            "url": target.url,
        }}),
    );
    attrs.insert("response_failed_stages".to_string(), json!(0));
    attrs.insert(
        "used_response_failed_compaction".to_string(),
        Value::Bool(false),
    );
    attrs.insert("compact_metrics".to_string(), Value::Null);
    attrs.insert(
        "used_response_failed_dialogue".to_string(),
        Value::Bool(false),
    );
    attrs.insert("dialogue_metrics".to_string(), Value::Null);
    attrs.insert(
        "used_input_variant_dialogue".to_string(),
        Value::Bool(false),
    );
    attrs.insert("input_variant_metrics".to_string(), Value::Null);
    attrs.insert("used_capacity_recovery".to_string(), Value::Bool(false));
    attrs.insert(
        "used_provider_bound_degradation".to_string(),
        Value::Bool(false),
    );
    attrs.insert("_provider_bound_body".to_string(), Value::Null);
    attrs.insert("input_dependencies".to_string(), input_dependencies);
    attrs.insert(
        "prompt_cache_key_removed".to_string(),
        Value::Bool(prompt_cache_key_removed),
    );
    attrs.insert("deadline".to_string(), json!(deadline));
    json!({"$object": "Exchange", "attrs": attrs})
}

pub(super) fn write_deadline_begin(handler: &Value) -> errors::Result<()> {
    if super::transport::handler_transport(handler).is_some() {
        return Ok(());
    }
    let _ = encoded::get_attr(handler, "wfile")?;
    let connection = encoded::get_attr(handler, "connection")?;
    let _ = encoded::get_attr(&connection, "gettimeout")?;
    Ok(())
}
