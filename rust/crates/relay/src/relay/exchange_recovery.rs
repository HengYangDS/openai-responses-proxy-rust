//! Bounded recovery state transitions of one upstream exchange.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Value, json};

use super::exchange::{bool_text, dict_bool, dict_int, exchange_log, tuple_pair};
use super::exchange_state::Exchange;
use super::transport::DownstreamTransport;
use super::{downstream, encoded, settings, telemetry};
use openai_responses_proxy_rust_protocol::protocol;
use openai_responses_proxy_rust_protocol::recovery::input as input_recovery;
use openai_responses_proxy_rust_protocol::replay::projection as replay_projection;

const RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED: &str =
    "response_failed_dialogue_recovery_accepted";

fn tuple_dependencies(value: &Value) -> Option<Value> {
    openai_responses_proxy_rust_runtime::json_value::tuple_items(value)
        .and_then(|parts| parts.get(2))
        .cloned()
}

/// Log the metrics of an accepted recovery.
pub(crate) fn accepted_recovery(exchange: &Exchange) -> errors::Result<()> {
    if exchange.used_capacity_recovery {
        telemetry::record_counter("input_capacity_recovery_accepted", 1);
        exchange_log(exchange, "input_capacity_recovery_accepted", "")?;
        return Ok(());
    }
    if exchange.used_input_variant_dialogue {
        return Ok(());
    }
    if exchange.used_response_failed_dialogue
        && let Some(metrics) = exchange.dialogue_metrics.as_ref()
    {
        telemetry::record_counter(RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED, 1);
        let stages = exchange.response_failed_stages;
        let detail = format!(
            "bytes={}->{} retained_messages={} dropped_input_items={} pair_safe_stages={stages} ",
            dict_int(metrics, "original_bytes")?,
            dict_int(metrics, "recovery_bytes")?,
            dict_int(metrics, "retained_messages")?,
            dict_int(metrics, "dropped_input_items")?,
        );
        exchange_log(
            exchange,
            RESPONSE_FAILED_DIALOGUE_RECOVERY_ACCEPTED,
            &detail,
        )?;
        return Ok(());
    }
    if exchange.used_response_failed_compaction
        && let Some(metrics) = exchange.compact_metrics.as_ref()
    {
        telemetry::record_counter("response_failed_compaction_accepted", 1);
        let detail = format!(
            "bytes={}->{} removed_inputs={} retained_inputs={} ",
            dict_int(metrics, "original_bytes")?,
            dict_int(metrics, "compact_bytes")?,
            dict_int(metrics, "removed_inputs")?,
            dict_int(metrics, "retained_inputs")?,
        );
        exchange_log(
            exchange,
            "response_failed_compact_recovery_accepted",
            &detail,
        )?;
    }
    Ok(())
}

pub(crate) fn input_variant_accepted(exchange: &Exchange) -> errors::Result<()> {
    let Some(metrics) = exchange.input_variant_metrics.as_ref() else {
        return Ok(());
    };
    if !(exchange.used_input_variant_dialogue && encoded::truthy(metrics)) {
        return Ok(());
    }
    telemetry::record_counter("input_variant_dialogue_recovery_accepted", 1);
    let detail = format!(
        "bytes={}->{} retained_messages={} dropped_input_items={} ",
        dict_int(metrics, "original_bytes")?,
        dict_int(metrics, "recovery_bytes")?,
        dict_int(metrics, "retained_messages")?,
        dict_int(metrics, "dropped_input_items")?,
    );
    exchange_log(
        exchange,
        "input_variant_dialogue_recovery_accepted",
        &detail,
    )
}

pub(crate) fn input_variant_exhausted(exchange: &Exchange, detail: &str) -> errors::Result<()> {
    telemetry::record_counter("input_variant_dialogue_recovery_exhausted", 1);
    telemetry::record_failure("input_variant_dialogue_recovery_exhausted");
    exchange_log(
        exchange,
        "input_variant_dialogue_recovery_exhausted",
        detail,
    )
}

pub(crate) fn prepare_provider_bound_degradation(exchange: &mut Exchange) -> errors::Result<bool> {
    if exchange.used_provider_bound_degradation {
        return Ok(false);
    }
    let literal = exchange
        .attempt_body
        .windows(b"encrypted_content".len())
        .any(|w| w == b"encrypted_content");
    let escaped = exchange.attempt_body.windows(2).any(|w| w == b"\\u");
    if !literal && !escaped {
        return Ok(false);
    }
    let projection = replay_projection::sanitize_responses_body(&exchange.attempt_body, true);
    let Some(projected) = projection.body else {
        return Ok(false);
    };
    if projection.metrics.omission_markers == 0 {
        return Ok(false);
    }
    let markers = projection.metrics.omission_markers;
    exchange.provider_bound_body = Some((projected, markers, projection.input_dependencies));
    Ok(true)
}

pub(crate) fn apply_provider_bound_degradation(exchange: &mut Exchange) -> errors::Result<bool> {
    let Some((body, markers, dependencies)) = exchange.provider_bound_body.take() else {
        return Ok(false);
    };
    exchange.used_provider_bound_degradation = true;
    let previous = exchange.attempt_body.len();
    let recovered_bytes = body.len();
    exchange.attempt_body = body;
    exchange.input_dependencies = dependencies;
    telemetry::record_counter("provider_bound_content_recovery_attempts", 1);
    exchange_log(
        exchange,
        "provider_bound_content_recovery",
        &format!("omission_markers={markers} bytes={previous}->{recovered_bytes} "),
    )?;
    Ok(true)
}

pub(crate) fn provider_bound_accepted(exchange: &Exchange) -> errors::Result<()> {
    if !exchange.used_provider_bound_degradation {
        return Ok(());
    }
    telemetry::record_counter("provider_bound_content_recovery_accepted", 1);
    exchange_log(exchange, "provider_bound_content_recovery_accepted", "")
}

pub(super) fn dependencies_option(exchange: &Exchange) -> errors::Result<Option<Value>> {
    let deps = &exchange.input_dependencies;
    Ok((!deps.is_null()).then(|| deps.clone()))
}

pub(super) fn prompt_removed(exchange: &Exchange) -> errors::Result<bool> {
    Ok(exchange.prompt_cache_key_removed)
}

pub(super) fn recover_input_variant(exchange: &mut Exchange) -> errors::Result<bool> {
    let body = exchange.attempt_body.clone();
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
    exchange.used_input_variant_dialogue = true;
    exchange.input_variant_metrics = Some(metrics.to_value());
    exchange.input_dependencies = recovered.dependencies;
    let previous = body.len();
    exchange.attempt_body = recovery;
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
    exchange: &mut Exchange,
    status_code: i64,
    disposition: &str,
) -> errors::Result<bool> {
    if !(status_code == 400 && disposition == "full") {
        return Ok(false);
    }
    let stages = exchange.response_failed_stages;
    if stages < settings::response_failed_max_stages() {
        let result = openai_responses_proxy_rust_protocol::recovery::compact_request(
            exchange.attempt_body.clone(),
            settings::response_failed_compaction_budget(),
            dependencies_option(exchange)?,
            Some(prompt_removed(exchange)?),
        )?;
        let (compact, metrics) = tuple_pair(&result);
        if let (Some(compact), Some(mut metrics), Some(dependencies)) =
            (compact, metrics, tuple_dependencies(&result))
        {
            telemetry::record_counter("response_failed_compaction_attempts", 1);
            let next_stage = stages + 1;
            exchange.response_failed_stages = next_stage;
            if let Some(map) = metrics.as_object_mut() {
                map.insert("stage".to_string(), json!(next_stage));
            }
            exchange.compact_metrics = Some(metrics.clone());
            exchange.used_response_failed_compaction = true;
            let previous = exchange.attempt_body.len();
            exchange.attempt_body = compact;
            exchange.input_dependencies = dependencies;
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
    if exchange.used_response_failed_dialogue {
        return Ok(false);
    }
    let result = openai_responses_proxy_rust_protocol::recovery::recover_dialogue(
        exchange.attempt_body.clone(),
        settings::response_failed_compaction_budget(),
        dependencies_option(exchange)?,
        Some(prompt_removed(exchange)?),
    )?;
    let (recovery, metrics) = tuple_pair(&result);
    let (Some(recovery), Some(metrics), Some(dependencies)) =
        (recovery, metrics, tuple_dependencies(&result))
    else {
        return Ok(false);
    };
    telemetry::record_counter("response_failed_dialogue_recovery_attempts", 1);
    exchange.used_response_failed_dialogue = true;
    exchange.dialogue_metrics = Some(metrics.clone());
    let previous = exchange.attempt_body.len();
    exchange.attempt_body = recovery;
    exchange.input_dependencies = dependencies;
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

pub(super) fn recover_capacity(exchange: &mut Exchange) -> errors::Result<bool> {
    let result = openai_responses_proxy_rust_protocol::recovery::compact_request(
        exchange.attempt_body.clone(),
        settings::response_failed_compaction_budget(),
        dependencies_option(exchange)?,
        Some(prompt_removed(exchange)?),
    )?;
    let (compact, metrics) = tuple_pair(&result);
    let (Some(compact), Some(metrics), Some(dependencies)) =
        (compact, metrics, tuple_dependencies(&result))
    else {
        exchange_log(
            exchange,
            "input_capacity_recovery_declined",
            "reason=required_input_retained ",
        )?;
        return Ok(false);
    };
    exchange.used_capacity_recovery = true;
    exchange.attempt_body = compact;
    exchange.input_dependencies = dependencies;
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

pub(super) fn recover_provider_bound_degradation(exchange: &mut Exchange) -> errors::Result<bool> {
    if !prepare_provider_bound_degradation(exchange)? {
        return Ok(false);
    }
    apply_provider_bound_degradation(exchange)
}

pub(super) fn exhaust_response_failed(
    exchange: &mut Exchange,
    transport: &dyn DownstreamTransport,
) -> errors::Result<()> {
    telemetry::record_counter("response_failed_recovery_exhausted", 1);
    telemetry::record_failure("response_failed_recovery_exhausted");
    let stages = exchange.response_failed_stages;
    let dialogue = exchange.used_response_failed_dialogue;
    let attempts = stages + i64::from(dialogue) + 1;
    let payload = protocol::recovery_exhausted_payload(attempts)?;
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
