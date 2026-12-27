//! Exchange state: one owner for the fields an upstream exchange carries across attempts.

use serde_json::Value;

use super::addressing;
use super::clock;
use super::settings;

/// One upstream exchange and the bounded recovery state its attempts carry.
///
/// Only the relay builds and reads an exchange, so its named fields are the accessors.
#[derive(Clone)]
pub(super) struct Exchange {
    pub(super) handler: Value,
    pub(super) method: String,
    pub(super) request_id: i64,
    pub(super) url: String,
    pub(super) origin: String,
    pub(super) headers: Value,
    pub(super) attempt_body: Vec<u8>,
    pub(super) deadline: f64,
    pub(super) input_dependencies: Value,
    pub(super) prompt_cache_key_removed: bool,
    pub(super) response_failed_stages: i64,
    pub(super) used_response_failed_compaction: bool,
    pub(super) compact_metrics: Option<Value>,
    pub(super) used_response_failed_dialogue: bool,
    pub(super) dialogue_metrics: Option<Value>,
    pub(super) used_input_variant_dialogue: bool,
    pub(super) input_variant_metrics: Option<Value>,
    pub(super) used_capacity_recovery: bool,
    pub(super) used_provider_bound_degradation: bool,
    pub(super) provider_bound_body: Option<(Vec<u8>, i64)>,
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

pub(super) fn build_exchange(request: ExchangeRequest<'_>) -> Exchange {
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
    Exchange {
        handler: handler.clone(),
        method: method.to_string(),
        request_id,
        url: target.url.clone(),
        origin: target.origin.clone(),
        headers: headers.clone(),
        attempt_body: body,
        deadline: clock::monotonic() + settings::upstream_timeout(),
        input_dependencies,
        prompt_cache_key_removed,
        response_failed_stages: 0,
        used_response_failed_compaction: false,
        compact_metrics: None,
        used_response_failed_dialogue: false,
        dialogue_metrics: None,
        used_input_variant_dialogue: false,
        input_variant_metrics: None,
        used_capacity_recovery: false,
        used_provider_bound_degradation: false,
        provider_bound_body: None,
    }
}
