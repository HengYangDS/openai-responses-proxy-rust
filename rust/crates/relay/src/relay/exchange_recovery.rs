//! Bounded recovery state transitions of one upstream exchange.

use crate::runtime::errors;
use serde_json::{Value, json};

use super::exchange::{
    attr, attr_bytes, attr_truthy, bool_text, bytes_value, dict_bool, dict_int, exchange_log, set,
    tuple_pair,
};
use super::transport::DownstreamTransport;
use super::{downstream, encoded, settings, telemetry};
use crate::protocol::recovery::input as input_recovery;
use crate::protocol::replay::projection as replay_projection;

const RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED: &str =
    "response_failed_dialogue_recovery_accepted";

/// `Exchange.accepted_recovery()`.
pub fn accepted_recovery(exchange: &Value) -> errors::Result<()> {
    if attr_truthy(exchange, "used_capacity_recovery")? {
        telemetry::record_counter("input_capacity_recovery_accepted", 1);
        exchange_log(exchange, "input_capacity_recovery_accepted", "")?;
        return Ok(());
    }
    if attr_truthy(exchange, "used_input_variant_dialogue")? {
        return Ok(());
    }
    if attr_truthy(exchange, "used_response_failed_dialogue")? {
        let metrics = attr(exchange, "dialogue_metrics")?;
        if !metrics.is_null() {
            telemetry::record_counter(RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED, 1);
            let stages = attr(exchange, "response_failed_stages")?;
            let stages = encoded::as_int(&stages).unwrap_or(0);
            let detail = format!(
                "bytes={}->{} retained_messages={} dropped_input_items={} pair_safe_stages={stages} ",
                dict_int(&metrics, "original_bytes")?,
                dict_int(&metrics, "recovery_bytes")?,
                dict_int(&metrics, "retained_messages")?,
                dict_int(&metrics, "dropped_input_items")?,
            );
            exchange_log(
                exchange,
                RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED,
                &detail,
            )?;
            return Ok(());
        }
    }
    if attr_truthy(exchange, "used_response_failed_compaction")? {
        let metrics = attr(exchange, "compact_metrics")?;
        if !metrics.is_null() {
            telemetry::record_counter("response_failed_compaction_accepted", 1);
            let detail = format!(
                "bytes={}->{} removed_inputs={} retained_inputs={} ",
                dict_int(&metrics, "original_bytes")?,
                dict_int(&metrics, "compact_bytes")?,
                dict_int(&metrics, "removed_inputs")?,
                dict_int(&metrics, "retained_inputs")?,
            );
            exchange_log(
                exchange,
                "response_failed_compact_recovery_accepted",
                &detail,
            )?;
        }
    }
    Ok(())
}

pub fn input_variant_accepted(exchange: &Value) -> errors::Result<()> {
    if !(attr_truthy(exchange, "used_input_variant_dialogue")?
        && encoded::truthy(&attr(exchange, "input_variant_metrics")?))
    {
        return Ok(());
    }
    telemetry::record_counter("input_variant_dialogue_recovery_accepted", 1);
    let metrics = attr(exchange, "input_variant_metrics")?;
    let detail = format!(
        "bytes={}->{} retained_messages={} dropped_input_items={} ",
        dict_int(&metrics, "original_bytes")?,
        dict_int(&metrics, "recovery_bytes")?,
        dict_int(&metrics, "retained_messages")?,
        dict_int(&metrics, "dropped_input_items")?,
    );
    exchange_log(
        exchange,
        "input_variant_dialogue_recovery_accepted",
        &detail,
    )
}

pub fn input_variant_exhausted(exchange: &Value, detail: &str) -> errors::Result<()> {
    telemetry::record_counter("input_variant_dialogue_recovery_exhausted", 1);
    telemetry::record_failure("input_variant_dialogue_recovery_exhausted");
    exchange_log(
        exchange,
        "input_variant_dialogue_recovery_exhausted",
        detail,
    )
}

pub fn prepare_provider_bound_degradation(exchange: &mut Value) -> errors::Result<bool> {
    if attr_truthy(exchange, "used_provider_bound_degradation")? {
        return Ok(false);
    }
    let body = attr_bytes(exchange, "attempt_body")?;
    let literal = body
        .windows(b"encrypted_content".len())
        .any(|w| w == b"encrypted_content");
    let escaped = body.windows(2).any(|w| w == b"\\u");
    if !literal && !escaped {
        return Ok(false);
    }
    let projection = replay_projection::sanitize_responses_body(&body, true);
    let Some(projected) = projection.body else {
        return Ok(false);
    };
    if projection.metrics.omission_markers == 0 {
        return Ok(false);
    }
    let markers = projection.metrics.omission_markers;
    set(
        exchange,
        "_provider_bound_body",
        json!({"$tuple": [bytes_value(&projected), markers]}),
    )?;
    Ok(true)
}

pub fn apply_provider_bound_degradation(exchange: &mut Value) -> errors::Result<bool> {
    let prepared = attr(exchange, "_provider_bound_body")?;
    if prepared.is_null() {
        return Ok(false);
    }
    let (body, markers) = tuple_pair(&prepared);
    let (Some(body), Some(markers)) = (body, markers) else {
        return Ok(false);
    };
    let markers = encoded::as_int(&markers).unwrap_or(0);
    set(exchange, "_provider_bound_body", Value::Null)?;
    set(
        exchange,
        "used_provider_bound_degradation",
        Value::Bool(true),
    )?;
    let previous = attr_bytes(exchange, "attempt_body")?.len();
    set(exchange, "attempt_body", bytes_value(&body))?;
    telemetry::record_counter("provider_bound_content_recovery_attempts", 1);
    exchange_log(
        exchange,
        "provider_bound_content_recovery",
        &format!(
            "omission_markers={markers} bytes={previous}->{} ",
            body.len()
        ),
    )?;
    Ok(true)
}

pub fn provider_bound_accepted(exchange: &Value) -> errors::Result<()> {
    if !attr_truthy(exchange, "used_provider_bound_degradation")? {
        return Ok(());
    }
    telemetry::record_counter("provider_bound_content_recovery_accepted", 1);
    exchange_log(exchange, "provider_bound_content_recovery_accepted", "")
}

pub(super) fn dependencies_option(exchange: &Value) -> errors::Result<Option<Value>> {
    let deps = attr(exchange, "input_dependencies")?;
    Ok((!deps.is_null()).then_some(deps))
}

pub(super) fn prompt_removed(exchange: &Value) -> errors::Result<bool> {
    attr_truthy(exchange, "prompt_cache_key_removed")
}

pub(super) fn recover_input_variant(exchange: &mut Value) -> errors::Result<bool> {
    let body = attr_bytes(exchange, "attempt_body")?;
    let diagnostic = input_recovery::diagnose(&body);
    exchange_log(
        exchange,
        "input_variant_validation_error",
        &format!("{} ", diagnostic.format()),
    )?;
    let recovered = input_recovery::build_recovery(
        &body,
        settings::response_failed_compaction_budget(),
        dependencies_option(exchange)?,
        Some(prompt_removed(exchange)?),
    )?;
    let (Some(recovery), Some(metrics)) = (recovered.recovery, recovered.metrics) else {
        return Ok(false);
    };
    telemetry::record_counter("input_variant_dialogue_recovery_attempts", 1);
    set(exchange, "used_input_variant_dialogue", Value::Bool(true))?;
    set(exchange, "input_variant_metrics", metrics.to_value())?;
    set(exchange, "input_dependencies", recovered.dependencies)?;
    let previous = body.len();
    set(exchange, "attempt_body", bytes_value(&recovery))?;
    exchange_log(
        exchange,
        "input_variant_dialogue_recovery",
        &format!(
            "bytes={previous}->{} retained_messages={} dropped_input_items={} cache_key_removed={} ",
            metrics.recovery_bytes,
            metrics.retained_messages,
            metrics.dropped_input_items,
            bool_text(metrics.prompt_cache_key_removed),
        ),
    )?;
    Ok(true)
}

pub(super) fn recover_response_failed(
    exchange: &mut Value,
    status_code: i64,
    disposition: &str,
) -> errors::Result<bool> {
    if !(status_code == 400 && disposition == "full") {
        return Ok(false);
    }
    let stages_value = attr(exchange, "response_failed_stages")?;
    let stages = encoded::as_int(&stages_value).unwrap_or(0) as i64;
    if stages < settings::response_failed_max_stages() {
        let result = crate::protocol::recovery::compact_request(
            attr_bytes(exchange, "attempt_body")?,
            settings::response_failed_compaction_budget(),
            dependencies_option(exchange)?,
            Some(prompt_removed(exchange)?),
        )?;
        let (compact, metrics) = tuple_pair(&result);
        if let (Some(compact), Some(mut metrics)) = (compact, metrics) {
            telemetry::record_counter("response_failed_compaction_attempts", 1);
            let next_stage = stages + 1;
            set(exchange, "response_failed_stages", json!(next_stage))?;
            if let Some(map) = metrics.as_object_mut() {
                map.insert("stage".to_string(), json!(next_stage));
            }
            set(exchange, "compact_metrics", metrics.clone())?;
            set(
                exchange,
                "used_response_failed_compaction",
                Value::Bool(true),
            )?;
            let previous = attr_bytes(exchange, "attempt_body")?.len();
            set(exchange, "attempt_body", bytes_value(&compact))?;
            let budget_met = dict_bool(&metrics, "budget_met", true)?;
            exchange_log(
                exchange,
                "response_failed_compact_recovery",
                &format!(
                    "stage={next_stage}/{} bytes={previous}->{} budget={} removed_inputs={} retained_inputs={} cache_key_removed={} budget_met={} ",
                    settings::response_failed_max_stages(),
                    dict_int(&metrics, "compact_bytes")?,
                    dict_int(&metrics, "budget_bytes")?,
                    dict_int(&metrics, "removed_inputs")?,
                    dict_int(&metrics, "retained_inputs")?,
                    bool_text(dict_bool(&metrics, "prompt_cache_key_removed", false)?),
                    bool_text(budget_met),
                ),
            )?;
            return Ok(true);
        }
    }
    if attr_truthy(exchange, "used_response_failed_dialogue")? {
        return Ok(false);
    }
    let result = crate::protocol::recovery::recover_dialogue(
        attr_bytes(exchange, "attempt_body")?,
        settings::response_failed_compaction_budget(),
        dependencies_option(exchange)?,
        Some(prompt_removed(exchange)?),
    )?;
    let (recovery, metrics) = tuple_pair(&result);
    let (Some(recovery), Some(metrics)) = (recovery, metrics) else {
        return Ok(false);
    };
    telemetry::record_counter("response_failed_dialogue_recovery_attempts", 1);
    set(exchange, "used_response_failed_dialogue", Value::Bool(true))?;
    set(exchange, "dialogue_metrics", metrics.clone())?;
    let previous = attr_bytes(exchange, "attempt_body")?.len();
    set(exchange, "attempt_body", bytes_value(&recovery))?;
    exchange_log(
        exchange,
        "response_failed_dialogue_recovery",
        &format!(
            "bytes={previous}->{} retained_messages={} dropped_input_items={} cache_key_removed={} ",
            dict_int(&metrics, "recovery_bytes")?,
            dict_int(&metrics, "retained_messages")?,
            dict_int(&metrics, "dropped_input_items")?,
            bool_text(dict_bool(&metrics, "prompt_cache_key_removed", false)?),
        ),
    )?;
    Ok(true)
}

pub(super) fn recover_capacity(exchange: &mut Value) -> errors::Result<bool> {
    let result = crate::protocol::recovery::compact_request(
        attr_bytes(exchange, "attempt_body")?,
        settings::response_failed_compaction_budget(),
        dependencies_option(exchange)?,
        Some(prompt_removed(exchange)?),
    )?;
    let (compact, metrics) = tuple_pair(&result);
    let (Some(compact), Some(metrics)) = (compact, metrics) else {
        exchange_log(
            exchange,
            "input_capacity_recovery_declined",
            "reason=required_input_retained ",
        )?;
        return Ok(false);
    };
    set(exchange, "used_capacity_recovery", Value::Bool(true))?;
    set(exchange, "attempt_body", bytes_value(&compact))?;
    telemetry::record_counter("input_capacity_recovery_attempts", 1);
    exchange_log(
        exchange,
        "input_capacity_recovery",
        &format!(
            "bytes={}->{} removed_inputs={} retained_inputs={} ",
            dict_int(&metrics, "original_bytes")?,
            dict_int(&metrics, "compact_bytes")?,
            dict_int(&metrics, "removed_inputs")?,
            dict_int(&metrics, "retained_inputs")?,
        ),
    )?;
    Ok(true)
}

pub(super) fn recover_provider_bound_degradation(exchange: &mut Value) -> errors::Result<bool> {
    if !prepare_provider_bound_degradation(exchange)? {
        return Ok(false);
    }
    apply_provider_bound_degradation(exchange)
}

pub(super) fn exhaust_response_failed(
    exchange: &mut Value,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    telemetry::record_counter("response_failed_recovery_exhausted", 1);
    telemetry::record_failure("response_failed_recovery_exhausted");
    let stages = encoded::as_int(&attr(exchange, "response_failed_stages")?).unwrap_or(0) as i64;
    let dialogue = attr_truthy(exchange, "used_response_failed_dialogue")?;
    let attempts = stages + i64::from(dialogue) + 1;
    let payload = crate::protocol::recovery::exhausted_payload(attempts)?;
    downstream::send_payload(
        transport,
        503,
        &payload,
        "application/json",
        Some("3"),
        false,
    )?;
    exchange_log(
        exchange,
        "response_failed_recovery_exhausted",
        &format!(
            "attempts={attempts} pair_safe_stages={stages} dialogue_recovery={} upstream_status=400 ",
            bool_text(dialogue),
        ),
    )
}
