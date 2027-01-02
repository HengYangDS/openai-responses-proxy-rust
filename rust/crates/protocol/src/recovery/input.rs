//! Bounded compatibility policy for Responses `input` validation failures.
//!
//! This module owns the only recovery admitted for the observed third-party
//! `validation_error` contract. It is pure request policy: no network, process,
//! logging, metrics, or conversation storage access belongs here.

use std::collections::BTreeSet;

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use crate::replay::items::{self, ToolRelationships};
use crate::replay::projection::sanitize_responses_body;
use crate::replay::values::{as_dict, as_list, is_str_value, str_equals, string_points};

use super::deps;
use super::json;

mod shape;

use shape::{
    KNOWN_CONTENT_TYPES, closed_label, known_item_types, sha256_hex, shape, size_bucket, value_kind,
};

const DIAGNOSTIC_FLAGS: [&str; 8] = [
    "matched_pairs",
    "unmatched_calls",
    "unmatched_outputs",
    "outputs_before_calls",
    "duplicate_calls",
    "duplicate_outputs",
    "missing_call_ids",
    "mismatched_output_types",
];

/// Content-free structural facts about one rejected Responses input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputDiagnostic {
    /// Bucket label of the input item count.
    pub input_items_bucket: String,
    /// Distinct item types with their counts.
    pub item_types: Vec<(String, String)>,
    /// Distinct content part types with their counts.
    pub content_types: Vec<(String, String)>,
    /// Whether every tool call has a matching output.
    pub matched_pairs: bool,
    /// Whether any tool call lacks an output.
    pub unmatched_calls: bool,
    /// Whether any tool output lacks a call.
    pub unmatched_outputs: bool,
    /// Whether any output appears before its call.
    pub outputs_before_calls: bool,
    /// Whether any call id appears more than once.
    pub duplicate_calls: bool,
    /// Whether any output id appears more than once.
    pub duplicate_outputs: bool,
    /// Whether any tool item lacks a call id.
    pub missing_call_ids: bool,
    /// Whether an output type does not match its call.
    pub mismatched_output_types: bool,
    /// The first incompatibility the projection reports, when any.
    pub first_incompatible_reason: String,
    /// Digest of the content-free input shape.
    pub shape_sha256: String,
}

impl InputDiagnostic {
    fn invalid_json(reason: String) -> Self {
        Self {
            first_incompatible_reason: reason,
            shape_sha256: "invalid-json".to_string(),
            input_items_bucket: "0".to_string(),
            ..Self::default()
        }
    }

    fn flags(&self) -> [bool; 8] {
        [
            self.matched_pairs,
            self.unmatched_calls,
            self.unmatched_outputs,
            self.outputs_before_calls,
            self.duplicate_calls,
            self.duplicate_outputs,
            self.missing_call_ids,
            self.mismatched_output_types,
        ]
    }

    fn set_flag(&mut self, name: &str, value: bool) {
        match name {
            "matched_pairs" => self.matched_pairs = value,
            "unmatched_calls" => self.unmatched_calls = value,
            "unmatched_outputs" => self.unmatched_outputs = value,
            "outputs_before_calls" => self.outputs_before_calls = value,
            "duplicate_calls" => self.duplicate_calls = value,
            "duplicate_outputs" => self.duplicate_outputs = value,
            "missing_call_ids" => self.missing_call_ids = value,
            "mismatched_output_types" => self.mismatched_output_types = value,
            _ => {}
        }
    }

    /// The encoded form of the `InputDiagnostic` instance.
    /// Render the diagnostic as an encoded `InputDiagnostic` object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut item_types = Map::new();
        for (key, value) in &self.item_types {
            item_types.insert(key.clone(), Value::String(value.clone()));
        }
        let mut content_types = Map::new();
        for (key, value) in &self.content_types {
            content_types.insert(key.clone(), Value::String(value.clone()));
        }
        let mut attrs = Map::new();
        attrs.insert(
            "input_items_bucket".to_string(),
            Value::String(self.input_items_bucket.clone()),
        );
        attrs.insert("item_types".to_string(), Value::Object(item_types));
        attrs.insert("content_types".to_string(), Value::Object(content_types));
        for (name, value) in DIAGNOSTIC_FLAGS.iter().zip(self.flags()) {
            attrs.insert((*name).to_string(), Value::Bool(value));
        }
        attrs.insert(
            "first_incompatible_reason".to_string(),
            Value::String(self.first_incompatible_reason.clone()),
        );
        attrs.insert(
            "shape_sha256".to_string(),
            Value::String(self.shape_sha256.clone()),
        );
        json!({"$object": "InputDiagnostic", "attrs": attrs})
    }

    /// Render a bounded, content-free diagnostic fragment.
    #[must_use]
    pub fn format(&self) -> String {
        super::diagnostic::format_diagnostic(&self.to_value()).unwrap_or_default()
    }
}

/// Non-content facts proving that a recovery request is materially smaller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRecoveryMetrics {
    /// Byte length of the rejected request body.
    pub original_bytes: i64,
    /// Byte length of the recovery candidate body.
    pub recovery_bytes: i64,
    /// Number of messages the recovery retains.
    pub retained_messages: i64,
    /// Number of input items the recovery drops.
    pub dropped_input_items: i64,
    /// Whether the recovery removed `prompt_cache_key`.
    pub prompt_cache_key_removed: bool,
}

impl InputRecoveryMetrics {
    /// Render the metrics as an encoded `RecoveryMetrics` object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut attrs = Map::new();
        attrs.insert("original_bytes".to_string(), json!(self.original_bytes));
        attrs.insert("recovery_bytes".to_string(), json!(self.recovery_bytes));
        attrs.insert(
            "retained_messages".to_string(),
            json!(self.retained_messages),
        );
        attrs.insert(
            "dropped_input_items".to_string(),
            json!(self.dropped_input_items),
        );
        attrs.insert(
            "prompt_cache_key_removed".to_string(),
            Value::Bool(self.prompt_cache_key_removed),
        );
        json!({"$object": "RecoveryMetrics", "attrs": attrs})
    }
}

/// The result of one input-dialogue recovery attempt.
#[derive(Debug)]
pub struct InputRecovery {
    /// The recovery request body, when recovery produced one.
    pub recovery: Option<Vec<u8>>,
    /// The recovery metrics, when recovery produced a candidate.
    pub metrics: Option<InputRecoveryMetrics>,
    /// The projected input dependencies for the request.
    pub dependencies: Value,
}

/// Observe raw structure and report the request owner's projection verdict.
#[must_use]
pub fn diagnose(raw: &[u8]) -> InputDiagnostic {
    let payload = json::loads(raw);
    let reason = sanitize_responses_body(raw, false)
        .reason
        .unwrap_or_default();
    let Some(payload) = payload else {
        return InputDiagnostic::invalid_json(reason);
    };
    let known_items = known_item_types();
    let shape_value = shape(&payload, 0, &known_items).to_value();
    let encoded = json::dumps(&shape_value, true, true).unwrap_or_default();
    let shape_sha256 = sha256_hex(&encoded);
    let input_items = as_dict(&payload)
        .and_then(|dict| dict.get("input").cloned())
        .and_then(|input| as_list(&input).map(<[Value]>::to_vec));
    let Some(input_items) = input_items else {
        return InputDiagnostic {
            first_incompatible_reason: reason,
            shape_sha256,
            input_items_bucket: "0".to_string(),
            ..InputDiagnostic::default()
        };
    };
    let mut state = DiagnosticState {
        shape_sha256,
        input_items: input_items.len(),
        first_reason: reason,
        item_types: Vec::new(),
        content_types: Vec::new(),
        relationships: ToolRelationships::new(),
        known_items,
    };
    for item in &input_items {
        state.observe(item);
    }
    state.finish()
}

struct DiagnosticState {
    shape_sha256: String,
    input_items: usize,
    first_reason: String,
    item_types: Vec<(String, i64)>,
    content_types: Vec<(String, i64)>,
    relationships: ToolRelationships,
    known_items: Vec<String>,
}

fn bump(counts: &mut Vec<(String, i64)>, key: &str) {
    if let Some(entry) = counts.iter_mut().find(|(name, _)| name == key) {
        entry.1 += 1;
    } else {
        counts.push((key.to_string(), 1));
    }
}

fn bucketed(counts: &[(String, i64)]) -> Vec<(String, String)> {
    counts
        .iter()
        .map(|(key, count)| (key.clone(), size_bucket(*count as usize).to_string()))
        .collect()
}

impl DiagnosticState {
    fn observe(&mut self, item: &Value) {
        let Some(dict) = as_dict(item) else {
            bump(&mut self.item_types, value_kind(item));
            return;
        };
        let policy = items::classify_input_item(&dict);
        let mut raw_type = dict.get("type").cloned();
        if policy.is_some() && dict.get("type").is_none() {
            raw_type = Some(Value::String("message".to_string()));
        }
        let label = closed_label(raw_type.as_ref(), &self.known_items);
        bump(&mut self.item_types, &label);
        self.observe_content(dict.get("content"));
        self.relationships.observe_item(&dict);
    }

    fn observe_content(&mut self, content: Option<&Value>) {
        let Some(content) = content else {
            return;
        };
        if is_str_value(content) {
            bump(&mut self.content_types, "string");
        } else if let Some(blocks) = as_list(content) {
            for block in blocks {
                self.observe_block(block);
            }
        }
    }

    fn observe_block(&mut self, block: &Value) {
        let Some(dict) = as_dict(block) else {
            bump(&mut self.content_types, value_kind(block));
            return;
        };
        let known: Vec<String> = KNOWN_CONTENT_TYPES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let label = closed_label(dict.get("type"), &known);
        bump(&mut self.content_types, &label);
    }

    fn finish(self) -> InputDiagnostic {
        let flags = self.relationships.diagnostic_flags();
        let mut diagnostic = InputDiagnostic {
            input_items_bucket: size_bucket(self.input_items).to_string(),
            item_types: bucketed(&self.item_types),
            content_types: bucketed(&self.content_types),
            first_incompatible_reason: self.first_reason,
            shape_sha256: self.shape_sha256,
            ..InputDiagnostic::default()
        };
        for flag in DIAGNOSTIC_FLAGS {
            diagnostic.set_flag(flag, flags.contains(flag));
        }
        diagnostic
    }
}

/// Keep admitted current-turn semantics in one strictly smaller request.
pub fn build_recovery(
    raw: &[u8],
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<InputRecovery> {
    let unchanged = InputRecovery {
        recovery: None,
        metrics: None,
        dependencies: input_dependencies.clone().unwrap_or(Value::Null),
    };
    if budget <= 0 {
        return Ok(unchanged);
    }
    let portable = sanitize_responses_body(raw, false);
    let Some(portable_body) = portable.body else {
        return Ok(unchanged);
    };
    let (Some(original), Some(payload)) = (json::loads(raw), json::loads(&portable_body)) else {
        return Ok(unchanged);
    };
    let (Some(original_dict), Some(payload_dict)) = (as_dict(&original), as_dict(&payload)) else {
        return Ok(unchanged);
    };
    let removed_cache_key =
        prompt_cache_key_removed.unwrap_or_else(|| original_dict.contains("prompt_cache_key"));
    let original_items = original_dict
        .get("input")
        .and_then(|input| as_list(input).map(<[Value]>::to_vec));
    let input_items = payload_dict
        .get("input")
        .and_then(|input| as_list(input).map(<[Value]>::to_vec));
    let (Some(original_items), Some(input_items)) = (original_items, input_items) else {
        return Ok(unchanged);
    };
    let dependencies_value = match input_dependencies {
        Some(value) => value,
        None => portable.input_dependencies.clone(),
    };
    let mut deps = deps::parse(&dependencies_value);
    let Some(turn) = items::current_turn(&input_items) else {
        return Ok(unchanged);
    };
    let required = deps.required()?.clone();
    let retained: BTreeSet<i64> = turn.retained.union(&required).copied().collect();
    if !deps.allows(&retained)? {
        return Ok(unchanged);
    }
    let mut dialogue: Vec<Value> = Vec::with_capacity(retained.len());
    for &index in &retained {
        let Some(item) = input_items.get(index as usize) else {
            return Err(errors::labelled(
                errors::INDEX_OUT_OF_RANGE,
                "index out of range",
            ));
        };
        dialogue.push(item.clone());
    }
    if dialogue.len() >= input_items.len() {
        return Ok(unchanged);
    }
    let mut candidate: Map<String, Value> = match &payload_dict {
        crate::replay::values::DictRef::Map(map) => (*map).clone(),
        crate::replay::values::DictRef::Pairs(pairs) => pairs
            .iter()
            .filter_map(|pair| {
                let [k, v] = pair.as_array()?.as_slice() else {
                    return None;
                };
                let key: String = string_points(k)?
                    .into_iter()
                    .filter_map(char::from_u32)
                    .collect();
                Some((key, v.clone()))
            })
            .collect(),
    };
    candidate.insert("input".to_string(), Value::Array(dialogue.clone()));
    let Ok(encoded) = json::dumps(&Value::Object(candidate), false, true) else {
        return Ok(unchanged);
    };
    let Some(recovery) = sanitize_responses_body(&encoded, false).body else {
        return Ok(unchanged);
    };
    if recovery.len() as i64 > budget || recovery.len() >= raw.len() {
        return Ok(unchanged);
    }
    let retained_vec: Vec<i64> = retained.iter().copied().collect();
    deps.retain(&retained_vec);
    let mut retained_messages: i64 = 0;
    for item in &dialogue {
        let Some(entries) = as_dict(item) else {
            return Err(deps::attr_error(&deps::type_name(item), "get"));
        };
        if entries
            .get("type")
            .is_some_and(|v| str_equals(v, "message"))
        {
            retained_messages += 1;
        }
    }
    Ok(InputRecovery {
        recovery: Some(recovery.clone()),
        metrics: Some(InputRecoveryMetrics {
            original_bytes: raw.len() as i64,
            recovery_bytes: recovery.len() as i64,
            retained_messages,
            dropped_input_items: original_items.len() as i64 - dialogue.len() as i64,
            prompt_cache_key_removed: removed_cache_key,
        }),
        dependencies: deps.to_value(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnose_reports_a_stable_shape_hash() {
        let raw = br#"{"model":"gpt-5","input":[{"type":"message","role":"user","content":"hi"}]}"#;
        let diag = diagnose(raw);
        assert_eq!(diag.input_items_bucket, "1");
        assert_eq!(
            diag.item_types,
            vec![("message".to_string(), "1".to_string())]
        );
        assert_eq!(
            diag.content_types,
            vec![("string".to_string(), "1".to_string())]
        );
        assert_eq!(diag.shape_sha256.len(), 64);
        assert!(diag.format().contains("input_items_bucket=1"));
    }

    #[test]
    fn diagnose_reports_invalid_json() {
        let diag = diagnose(b"not json");
        assert_eq!(diag.shape_sha256, "invalid-json");
        assert_eq!(diag.first_incompatible_reason, "invalid_json");
    }

    #[test]
    fn build_recovery_keeps_current_turn_within_budget() {
        let old = "x".repeat(120);
        let raw = format!(
            r#"{{"model":"gpt-5","store":false,"input":[{{"type":"message","role":"system","content":"sys"}},{{"type":"message","role":"user","content":"{old}"}},{{"type":"message","role":"assistant","content":"{old} answer"}},{{"type":"message","role":"user","content":"new"}}]}}"#
        )
        .into_bytes();
        let out = build_recovery(&raw, 10000, None, None).unwrap();
        let recovery = out.recovery.unwrap();
        let text = String::from_utf8(recovery.clone()).unwrap();
        assert!(text.contains("new"));
        assert!(!text.contains("old answer"));
        let metrics = out.metrics.unwrap();
        assert_eq!(metrics.original_bytes, raw.len() as i64);
        assert_eq!(metrics.recovery_bytes, recovery.len() as i64);
        assert_eq!(metrics.dropped_input_items, 2);
    }
}
