//! Secret-free process telemetry and runtime status projection.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use openai_responses_proxy_rust_protocol::protocol::encode::encode_value;
use openai_responses_proxy_rust_protocol::protocol::json::{decode_json_bytes, parse_json};
use serde_json::{Map, Value, json};

use super::clock;
use super::encoded;
use openai_responses_proxy_rust_runtime::errors;

const COUNTER_NAMES: [&str; 29] = [
    "responses_received",
    "responses_completed",
    "provider_rate_limits",
    "provider_rate_limit_cooldown_hits",
    "provider_unavailable_cooldown_hits",
    "streams_completed",
    "streams_incomplete",
    "streams_failed",
    "streams_pre_content_reconnect_attempts",
    "streams_pre_content_exhausted",
    "upstream_outcome_unknown",
    "stream_projection_failures",
    "response_failed_compaction_attempts",
    "response_failed_compaction_accepted",
    "response_failed_dialogue_recovery_attempts",
    "response_failed_dialogue_recovery_accepted",
    "response_failed_recovery_exhausted",
    "input_variant_dialogue_recovery_attempts",
    "input_variant_dialogue_recovery_accepted",
    "input_variant_dialogue_recovery_exhausted",
    "input_capacity_recovery_attempts",
    "input_capacity_recovery_accepted",
    "input_capacity_recovery_rejected",
    "provider_bound_content_recovery_attempts",
    "provider_bound_content_recovery_accepted",
    "encrypted_replayed_reasoning_items_stripped",
    "encrypted_replay_content_blocks_stripped",
    "invalid_responses_success_bodies",
    "unreplayable_images_stripped",
];

#[derive(Debug)]
struct Metrics {
    started_at: f64,
    counters: BTreeMap<String, i64>,
    upstream: BTreeMap<String, i64>,
    last_failure: Option<(String, i64)>,
}

#[derive(Default, Debug)]
pub(crate) struct TelemetryState {
    inner: Mutex<Option<Metrics>>,
}

impl TelemetryState {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn metrics(&self) -> MutexGuard<'_, Option<Metrics>> {
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.is_none() {
            let counters = COUNTER_NAMES
                .iter()
                .map(|name| ((*name).to_string(), 0))
                .collect();
            *guard = Some(Metrics {
                started_at: clock::wall_seconds(),
                counters,
                upstream: BTreeMap::new(),
                last_failure: None,
            });
        }
        guard
    }

    pub(crate) fn record_counter(&self, name: &str, amount: i64) {
        let mut guard = self.metrics();
        if let Some(metrics) = guard.as_mut() {
            *metrics.counters.entry(name.to_string()).or_insert(0) += amount.max(0);
        }
    }

    pub(crate) fn record_upstream_classification(&self, name: &str) {
        let mut guard = self.metrics();
        if let Some(metrics) = guard.as_mut() {
            *metrics.upstream.entry(name.to_string()).or_insert(0) += 1;
        }
    }

    pub(crate) fn record_failure(&self, classification: &str) {
        let mut guard = self.metrics();
        if let Some(metrics) = guard.as_mut() {
            metrics.last_failure = Some((classification.to_string(), clock::wall_seconds() as i64));
        }
    }

    pub(crate) fn record_sanitization(&self, metrics: &SanitizationMetrics) {
        self.record_counter(
            "encrypted_replayed_reasoning_items_stripped",
            metrics.reasoning_items,
        );
        self.record_counter(
            "encrypted_replay_content_blocks_stripped",
            metrics.encrypted_blocks,
        );
        self.record_counter("unreplayable_images_stripped", metrics.local_image_items);
    }
}

pub(crate) fn record_counter(name: &str, amount: i64) {
    super::context::current()
        .telemetry
        .record_counter(name, amount);
}

pub(crate) fn record_upstream_classification(name: &str) {
    super::context::current()
        .telemetry
        .record_upstream_classification(name);
}

pub(crate) fn record_failure(classification: &str) {
    super::context::current()
        .telemetry
        .record_failure(classification);
}

#[derive(Default)]
pub(crate) struct SanitizationMetrics {
    pub reasoning_items: i64,
    pub encrypted_blocks: i64,
    pub local_image_items: i64,
}

pub(crate) fn record_sanitization(metrics: &SanitizationMetrics) {
    super::context::current()
        .telemetry
        .record_sanitization(metrics);
}

fn json_loads(payload: &[u8]) -> Option<Value> {
    let chars = decode_json_bytes(payload)?;
    let value = parse_json(&chars)?;
    Some(encode_value(&value))
}

pub(crate) fn classify_upstream_failure(
    status_code: i64,
    payload: &[u8],
    disposition: &str,
    exact: bool,
) -> String {
    let mut error: Option<Value> = None;
    if status_code == 400 {
        let document = json_loads(payload);
        let error_field = document
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|map| map.get("error"))
            .cloned();
        if let Some(Value::Object(map)) = &error_field
            && map
                .get("type")
                .is_some_and(|v| encoded::str_equals(v, "invalid_request_error"))
            && map
                .get("code")
                .is_some_and(|v| encoded::str_equals(v, "invalid_encrypted_content"))
        {
            return "provider_bound_encrypted_content".to_string();
        }
        error = error_field;
    }
    let blocked = match &error {
        Some(Value::Object(map)) => {
            map.get("type")
                .is_some_and(|v| encoded::str_equals(v, "invalid_request_error"))
                && map
                    .get("code")
                    .is_some_and(|v| encoded::str_equals(v, "invalid_prompt"))
                && map
                    .get("message")
                    .and_then(encoded::str_text)
                    .is_some_and(|text| text.starts_with("Request blocked."))
        }
        _ => false,
    };
    let special = match (exact, status_code, disposition, blocked) {
        (true, 400, "", false) => Some("input_variant_validation_error"),
        (false, 400, "full", false) => Some("response_failed"),
        (false, 400, "full", true) => Some("blocked_invalid_prompt"),
        _ => None,
    };
    if let Some(label) = special {
        return label.to_string();
    }
    let mut parts = vec![format!("http_{status_code}")];
    if !disposition.is_empty() {
        parts.push(disposition.to_string());
    }
    parts.join("_")
}

fn map_into_value(map: BTreeMap<String, i64>) -> Value {
    let mut out = Map::new();
    for (key, value) in map {
        out.insert(key, json!(value));
    }
    Value::Object(out)
}

impl TelemetryState {
    pub(crate) fn status(
        &self,
        release: &str,
        serving_payload_sha256: Option<&str>,
        release_receipt_sha256: Option<&str>,
        admission: &Value,
        runtime_identity: &Value,
        resolver: &Value,
    ) -> errors::Result<Value> {
        let (uptime, counters, upstream, last_failure) = {
            let mut guard = self.metrics();
            let Some(metrics) = guard.as_mut() else {
                return Ok(Value::Null);
            };
            let uptime = (clock::wall_seconds() - metrics.started_at).max(0.0) as i64;
            let last_failure = metrics.last_failure.as_ref().map(|(classification, at)| {
                let mut map = Map::new();
                map.insert("classification".to_string(), json!(classification));
                map.insert("at_unix".to_string(), json!(at));
                Value::Object(map)
            });
            (
                uptime,
                metrics.counters.clone(),
                metrics.upstream.clone(),
                last_failure.unwrap_or(Value::Null),
            )
        };
        let mut snapshot: Vec<(Value, Value)> = Vec::new();
        let mut put = |key: &str, value: Value| {
            snapshot.push((Value::String(key.to_string()), value));
        };
        put("release", json!(release));
        put(
            "serving_payload_sha256",
            serving_payload_sha256.map_or(Value::Null, |s| json!(s)),
        );
        put(
            "release_receipt_sha256",
            release_receipt_sha256.map_or(Value::Null, |s| json!(s)),
        );
        put("uptime_seconds", json!(uptime));
        put("counters", map_into_value(counters));
        put("upstream_classifications", map_into_value(upstream));
        put("last_failure", last_failure);
        let resolver_entries = dict_entries_from(resolver)?;
        snapshot.push((
            Value::String("resolver".to_string()),
            entries_to_value(resolver_entries)?,
        ));
        snapshot_update(&mut snapshot, admission)?;
        snapshot_update(&mut snapshot, runtime_identity)?;
        entries_to_value(snapshot)
    }
}

fn is_marker_object(map: &Map<String, Value>) -> Option<&str> {
    if map.len() != 1 {
        return None;
    }
    let key = map.keys().next()?.as_str();
    if key.starts_with('$') && key != "$dict" && key != "$object" {
        Some(key)
    } else {
        None
    }
}

fn mapping_entries(value: &Value) -> Option<Vec<(Value, Value)>> {
    if let Value::Object(map) = value
        && is_marker_object(map).is_some()
    {
        return None;
    }
    encoded::dict_entries(value)
}

fn iterable_items(value: &Value) -> Option<Vec<Value>> {
    match value {
        Value::String(text) => Some(
            text.chars()
                .map(|ch| Value::String(ch.to_string()))
                .collect(),
        ),
        Value::Array(items) => Some(items.clone()),
        Value::Object(map) => {
            if let Some(marker) = is_marker_object(map) {
                return match marker {
                    "$tuple" | "$set" | "$bytes" => map.get(marker)?.as_array().cloned(),
                    _ => None,
                };
            }
            if encoded::instance_name_of(map).is_some() {
                return None;
            }
            if map.len() == 2 && map.contains_key("$repr") && map.contains_key("text") {
                return None;
            }
            let entries = encoded::dict_entries(value)?;
            Some(entries.into_iter().map(|(key, _)| key).collect())
        }
        _ => None,
    }
}

fn sequence_items(value: &Value) -> Option<Vec<Value>> {
    if let Some(entries) = mapping_entries(value) {
        return Some(entries.into_iter().map(|(key, _)| key).collect());
    }
    iterable_items(value)
}

fn dict_entries_from(value: &Value) -> errors::Result<Vec<(Value, Value)>> {
    if let Some(entries) = mapping_entries(value) {
        return Ok(entries);
    }
    let Some(items) = iterable_items(value) else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "value of type '{}' is not iterable",
                encoded::type_name(value)
            ),
        ));
    };
    let mut entries = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(parts) = sequence_items(item) else {
            return Err(errors::labelled(
                errors::INVALID_TYPE,
                "value is not iterable",
            ));
        };
        if parts.len() != 2 {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                &format!(
                    "mapping entry #{index} has length {}; expected 2",
                    parts.len()
                ),
            ));
        }
        let mut parts = parts.into_iter();
        let key = parts.next().unwrap_or(Value::Null);
        let value = parts.next().unwrap_or(Value::Null);
        entries.push((key, value));
    }
    Ok(entries)
}

fn unhashable_key(key: &Value) -> Option<String> {
    match key {
        Value::Array(_) => Some(encoded::type_name(key)),
        Value::Object(map) => {
            if map.len() == 1 && map.contains_key("$tuple") {
                return None;
            }
            if map.len() == 1 && map.contains_key("$set") {
                return Some(encoded::type_name(key));
            }
            if map.len() == 2 && map.contains_key("$repr") && map.contains_key("text") {
                return Some(encoded::type_name(key));
            }
            if encoded::instance_name_of(map).is_some() {
                return None;
            }
            Some(encoded::type_name(key))
        }
        _ => None,
    }
}

fn entries_to_value(entries: Vec<(Value, Value)>) -> errors::Result<Value> {
    let mut merged: Vec<(Value, Value)> = Vec::new();
    for (key, value) in entries {
        if let Some(kind) = unhashable_key(&key) {
            return Err(errors::labelled(
                errors::INVALID_TYPE,
                &format!("value of type '{kind}' cannot be used as a mapping key"),
            ));
        }
        if let Some((_, existing)) = merged
            .iter_mut()
            .find(|(old, _)| encoded::value_eq(old, &key))
        {
            *existing = value;
        } else {
            merged.push((key, value));
        }
    }
    if merged
        .iter()
        .all(|(key, _)| matches!(key, Value::String(_)))
    {
        let mut map = Map::new();
        for (key, value) in merged {
            if let Value::String(key) = key {
                map.insert(key, value);
            }
        }
        Ok(Value::Object(map))
    } else {
        let pairs: Vec<Value> = merged.into_iter().map(|(k, v)| json!([k, v])).collect();
        Ok(json!({"$dict": pairs}))
    }
}

fn snapshot_update(snapshot: &mut Vec<(Value, Value)>, value: &Value) -> errors::Result<()> {
    for (key, item) in dict_entries_from(value)? {
        if let Some(kind) = unhashable_key(&key) {
            return Err(errors::labelled(
                errors::INVALID_TYPE,
                &format!("value of type '{kind}' cannot be used as a mapping key"),
            ));
        }
        if let Some((_, existing)) = snapshot
            .iter_mut()
            .find(|(old, _)| encoded::value_eq(old, &key))
        {
            *existing = item;
        } else {
            snapshot.push((key, item));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_keys_use_product_type_names() {
        let array = errors::labelled(
            errors::INVALID_TYPE,
            "value of type 'array' cannot be used as a mapping key",
        );
        assert_eq!(
            entries_to_value(vec![(json!([1]), json!(2))]).unwrap_err(),
            array
        );
        let object = errors::labelled(
            errors::INVALID_TYPE,
            "value of type 'object' cannot be used as a mapping key",
        );
        assert_eq!(
            entries_to_value(vec![(json!({"a": 1}), json!(2))]).unwrap_err(),
            object
        );
    }
}
