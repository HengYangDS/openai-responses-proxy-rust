//! Normalize a Responses request envelope and report its replay outcome.
//!
//! Input grammar and relationship projection belong to the replay input owner.
//! Request-local normalization never changes the client's conversation history.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::input::project_input;
use super::values::{DictRef, as_dict, as_list, is_str_value, str_equals, string_points, value_eq};

const PROVIDER_BINDINGS: [&str; 3] = ["previous_response_id", "conversation", "prompt_cache_key"];
const ENCRYPTED_INCLUDE: &str = "reasoning.encrypted_content";

/// Secret-free aggregate changes made by one replay projection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectionMetrics {
    /// Number of provider binding fields removed.
    pub provider_bindings: i64,
    /// Number of reasoning items removed.
    pub reasoning_items: i64,
    /// Number of reference items removed.
    pub reference_items: i64,
    /// Number of search items removed.
    pub search_items: i64,
    /// Number of item ids removed.
    pub item_ids: i64,
    /// Number of encrypted blocks removed or degraded.
    pub encrypted_blocks: i64,
    /// Number of omission markers inserted.
    pub omission_markers: i64,
    /// Number of local image items removed.
    pub local_image_items: i64,
    /// Number of empty tool outputs replaced with an omission marker.
    pub empty_tool_outputs: i64,
    /// Number of input items changed by projection.
    pub changed_items: i64,
    /// Whether `store` was normalized.
    pub store_normalized: bool,
    /// Whether `include` was trimmed.
    pub include_trimmed: bool,
}

/// Replay outcome with wire data, request provenance and diagnostics separate.
#[derive(Clone, Debug)]
pub struct ProjectionResult {
    /// The projected request body, when the projection produced one.
    pub body: Option<Vec<u8>>,
    /// The projection status: `clean`, `projected` or `rejected`.
    pub status: &'static str,
    /// The aggregate projection counters.
    pub metrics: ProjectionMetrics,
    /// The rejection or unsupported reason, when the request was not projected.
    pub reason: Option<String>,
    /// Whether `prompt_cache_key` was removed.
    pub prompt_cache_key_removed: bool,
    /// The projected input dependencies.
    pub input_dependencies: Value,
}

impl ProjectionResult {
    fn rejected(reason: &str) -> Self {
        Self {
            body: None,
            status: "rejected",
            metrics: ProjectionMetrics::default(),
            reason: Some(reason.to_string()),
            prompt_cache_key_removed: false,
            input_dependencies: empty_dependencies(),
        }
    }

    /// Project the structured outcome into one bounded operational note.
    #[must_use]
    pub fn diagnostic(&self) -> String {
        if self.status == "rejected" {
            return format!("rejected {}", self.reason.as_deref().unwrap_or("unknown"));
        }
        if self.status == "clean" {
            return "clean portable_replay".to_string();
        }
        let m = &self.metrics;
        format!(
            "projected provider_bindings={} reasoning_items={} reference_items={} search_items={} \
             item_ids={} encrypted_blocks={} omission_markers={} local_image_items={} \
             empty_tool_outputs={} store_normalized={} include_trimmed={}",
            m.provider_bindings,
            m.reasoning_items,
            m.reference_items,
            m.search_items,
            m.item_ids,
            m.encrypted_blocks,
            m.omission_markers,
            m.local_image_items,
            m.empty_tool_outputs,
            bool_text(m.store_normalized),
            bool_text(m.include_trimmed),
        )
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn empty_dependencies() -> Value {
    json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": []}}})
}

fn finite_loads(raw: &[u8], max_expanded_bytes: usize) -> Result<Value, &'static str> {
    let parsed = crate::protocol::json::parse_json_bytes_bounded(raw, max_expanded_bytes).map_err(
        |failure| match failure {
            crate::protocol::json::ParseFailure::Invalid => "invalid_json",
            crate::protocol::json::ParseFailure::ExpansionLimit => "request_expansion_limit",
        },
    )?;
    if !is_finite(&parsed) {
        return Err("invalid_json");
    }
    Ok(crate::protocol::encode::encode_value(&parsed))
}

fn is_finite(value: &crate::protocol::json::JVal) -> bool {
    match value {
        crate::protocol::json::JVal::Float(f) => f.is_finite(),
        crate::protocol::json::JVal::Array(items) => items.iter().all(is_finite),
        crate::protocol::json::JVal::Object(entries) => entries.iter().all(|(_, v)| is_finite(v)),
        _ => true,
    }
}

fn metric_i64(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::Object(o)) if o.len() == 1 => o
            .get("$int")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        _ => 0,
    }
}

fn rejected_reason(error: &errors::ProductError) -> String {
    error
        .message_of(errors::PROJECTION_REJECTED)
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string())
}

/// Sanitize a Responses request body; `degrade_encrypted_agents` selects whether encrypted agent messages are degraded.
#[must_use]
pub fn sanitize_responses_body(raw: &[u8], degrade_encrypted_agents: bool) -> ProjectionResult {
    sanitize_responses_body_with_limit(
        raw,
        degrade_encrypted_agents,
        crate::protocol::json::MAX_EXPANDED_REQUEST_BYTES,
    )
}

fn sanitize_responses_body_with_limit(
    raw: &[u8],
    degrade_encrypted_agents: bool,
    max_expanded_bytes: usize,
) -> ProjectionResult {
    let payload_value = match finite_loads(raw, max_expanded_bytes) {
        Ok(value) => value,
        Err(reason) => return ProjectionResult::rejected(reason),
    };
    let Some(payload) = as_dict(&payload_value) else {
        return ProjectionResult::rejected("request_not_object");
    };
    let prompt_cache_key_removed = payload.contains("prompt_cache_key");
    let mut candidate: Map<String, Value> = match &payload {
        DictRef::Map(map) => (*map).clone(),
        DictRef::Pairs(pairs) => pairs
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
    let store_normalized = !matches!(candidate.get("store"), Some(Value::Bool(false)));
    candidate.insert("store".to_string(), Value::Bool(false));
    let provider_bindings = PROVIDER_BINDINGS
        .iter()
        .filter(|field| candidate.contains_key(**field))
        .count() as i64;
    for field in PROVIDER_BINDINGS {
        candidate.remove(field);
    }

    let mut include_trimmed = false;
    if let Some(include) = candidate.get("include").cloned().filter(|v| !v.is_null()) {
        let Some(items) = as_list(&include) else {
            return ProjectionResult::rejected("invalid_include");
        };
        if !items.iter().all(is_str_value) {
            return ProjectionResult::rejected("invalid_include");
        }
        let trimmed: Vec<Value> = items
            .iter()
            .filter(|value| !str_equals(value, ENCRYPTED_INCLUDE))
            .cloned()
            .collect();
        include_trimmed = trimmed.len() != items.len();
        candidate.insert("include".to_string(), Value::Array(trimmed));
    }

    let mut metrics = ProjectionMetrics::default();
    let mut input_dependencies = empty_dependencies();
    match candidate.get("input").cloned() {
        Some(raw_input) if string_points(&raw_input).is_some() => {
            if string_points(&raw_input).is_some_and(|points| points.is_empty()) {
                return ProjectionResult::rejected("empty_input");
            }
        }
        Some(raw_input) => {
            let Some(items) = as_list(&raw_input) else {
                return ProjectionResult::rejected("invalid_input");
            };
            match project_input(items.to_vec(), degrade_encrypted_agents) {
                Ok(out) => {
                    let parts = openai_responses_proxy_rust_runtime::json_value::tuple_items(&out);
                    let projected = parts
                        .and_then(|p| p.first())
                        .cloned()
                        .unwrap_or(Value::Null);
                    let metric_map = parts.and_then(|p| p.get(1));
                    if let Some(map) = metric_map {
                        metrics.reasoning_items = metric_i64(map.get("reasoning_items"));
                        metrics.reference_items = metric_i64(map.get("reference_items"));
                        metrics.search_items = metric_i64(map.get("search_items"));
                        metrics.item_ids = metric_i64(map.get("item_ids"));
                        metrics.encrypted_blocks = metric_i64(map.get("encrypted_blocks"));
                        metrics.omission_markers = metric_i64(map.get("omission_markers"));
                        metrics.local_image_items = metric_i64(map.get("local_image_items"));
                        metrics.empty_tool_outputs = metric_i64(map.get("empty_tool_outputs"));
                        metrics.changed_items = metric_i64(map.get("changed_items"));
                    }
                    input_dependencies = parts
                        .and_then(|p| p.get(2))
                        .cloned()
                        .unwrap_or_else(empty_dependencies);
                    candidate.insert("input".to_string(), projected);
                }
                Err(error) => {
                    return ProjectionResult::rejected(&rejected_reason(&error));
                }
            }
        }
        None => return ProjectionResult::rejected("invalid_input"),
    }

    let metrics_any = [
        metrics.reasoning_items,
        metrics.reference_items,
        metrics.search_items,
        metrics.item_ids,
        metrics.encrypted_blocks,
        metrics.omission_markers,
        metrics.local_image_items,
        metrics.empty_tool_outputs,
        metrics.changed_items,
    ]
    .iter()
    .any(|&value| value != 0);
    let candidate_value = Value::Object(candidate);
    let changed = store_normalized
        || provider_bindings != 0
        || include_trimmed
        || metrics_any
        || !value_eq(&candidate_value, &payload_value);
    if !changed {
        return ProjectionResult {
            body: Some(raw.to_vec()),
            status: "clean",
            metrics: ProjectionMetrics::default(),
            reason: None,
            prompt_cache_key_removed,
            input_dependencies,
        };
    }
    let Ok(encoded) = crate::protocol::encode::dumps(&candidate_value, false, false) else {
        return ProjectionResult::rejected("serialization_failed");
    };
    metrics.provider_bindings = provider_bindings;
    metrics.store_normalized = store_normalized;
    metrics.include_trimmed = include_trimmed;
    ProjectionResult {
        body: Some(encoded),
        status: "projected",
        metrics,
        reason: None,
        prompt_cache_key_removed,
        input_dependencies,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_request_is_returned_unchanged() {
        let raw = br#"{"model":"gpt-5","store":false,"input":"hello"}"#;
        let out = sanitize_responses_body(raw, false);
        assert_eq!(out.status, "clean");
        assert_eq!(out.body.as_deref(), Some(&raw[..]));
        assert_eq!(out.diagnostic(), "clean portable_replay");
    }

    #[test]
    fn provider_bindings_and_store_are_normalized() {
        let raw = br#"{"model":"gpt-5","store":true,"prompt_cache_key":"k","previous_response_id":"p","input":"hi"}"#;
        let out = sanitize_responses_body(raw, false);
        assert_eq!(out.status, "projected");
        assert_eq!(out.metrics.provider_bindings, 2);
        assert!(out.metrics.store_normalized);
        assert!(out.prompt_cache_key_removed);
        let text = String::from_utf8(out.body.clone().unwrap()).unwrap();
        assert_eq!(text, r#"{"model":"gpt-5","store":false,"input":"hi"}"#);
        assert!(
            out.diagnostic()
                .starts_with("projected provider_bindings=2 ")
        );
    }

    #[test]
    fn invalid_include_and_input_are_rejected() {
        let bad_include = br#"{"store":false,"include":[1],"input":"hi"}"#;
        assert_eq!(
            sanitize_responses_body(bad_include, false)
                .reason
                .as_deref(),
            Some("invalid_include")
        );
        let bad_input = br#"{"store":false,"input":{}}"#;
        assert_eq!(
            sanitize_responses_body(bad_input, false).reason.as_deref(),
            Some("invalid_input")
        );
        let empty_input = br#"{"store":false,"input":""}"#;
        assert_eq!(
            sanitize_responses_body(empty_input, false)
                .reason
                .as_deref(),
            Some("empty_input")
        );
        let not_object = br#"[]"#;
        assert_eq!(
            sanitize_responses_body(not_object, false).reason.as_deref(),
            Some("request_not_object")
        );
        let nan = br#"{"input":NaN}"#;
        assert_eq!(
            sanitize_responses_body(nan, false).reason.as_deref(),
            Some("invalid_json")
        );
    }

    #[test]
    fn encrypted_include_is_trimmed() {
        let raw =
            br#"{"store":false,"include":["reasoning.encrypted_content","message"],"input":"hi"}"#;
        let out = sanitize_responses_body(raw, false);
        assert!(out.metrics.include_trimmed);
        let text = String::from_utf8(out.body.unwrap()).unwrap();
        assert_eq!(
            text,
            r#"{"store":false,"include":["message"],"input":"hi"}"#
        );
    }

    #[test]
    fn expanded_request_size_limit_rejects_wide_arrays() {
        let wide = br#"{"input":[1,2,3,4,5,6,7,8]}"#;
        let estimate = crate::protocol::json::estimated_value_bytes(
            &crate::protocol::json::parse_json(
                &crate::protocol::json::decode_json_bytes(wide).unwrap(),
            )
            .unwrap(),
        );
        assert_eq!(
            finite_loads(wide, estimate - 1).unwrap_err(),
            "request_expansion_limit"
        );
        assert!(finite_loads(wide, estimate).is_ok());
        assert_eq!(
            finite_loads(br#"{"input":NaN}"#, 4096).unwrap_err(),
            "invalid_json"
        );
        assert_eq!(
            sanitize_responses_body_with_limit(wide, false, estimate - 1)
                .reason
                .as_deref(),
            Some("request_expansion_limit")
        );
        let node = size_of::<Value>();
        let jval = size_of::<crate::protocol::json::JVal>();
        let entry = size_of::<(Vec<u32>, crate::protocol::json::JVal)>();
        let nested = crate::protocol::json::parse_json(
            &crate::protocol::json::decode_json_bytes(br#"{"a":["bb",true]}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(
            crate::protocol::json::estimated_value_bytes(&nested),
            node + entry * 4
                + node
                + size_of::<u32>() * 4
                + 8
                + node
                + node
                + size_of::<u32>() * 4
                + 8
                + node
                + jval * 4
        );
        let surrogate = crate::protocol::json::parse_json(
            &crate::protocol::json::decode_json_bytes(br#""\ud800\ud800""#).unwrap(),
        )
        .unwrap();
        assert_eq!(
            crate::protocol::json::estimated_value_bytes(&surrogate),
            node * 7 + size_of::<u32>() * 4 + 6
        );
    }
}
