//! Request-local recovery: envelope sanitizing, bounded compaction and dialogue recovery.

use std::collections::BTreeSet;

use crate::replay::input::project_input;
use crate::replay::items::{self, CurrentTurn};
use crate::replay::values::{
    as_dict, as_list, is_nonempty_str, is_str_value, str_equals, string_points, truthy,
};
use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::deps::{self, Deps};
use super::json;
use dict::{
    dict_contains, dict_get, dict_remove, dict_to_value, dicts_equal, entries_of, map_of, set,
};

mod dict;

const PROVIDER_BINDINGS: [&str; 3] = ["previous_response_id", "conversation", "prompt_cache_key"];
const ENCRYPTED_INCLUDE: &str = "reasoning.encrypted_content";

pub struct Sanitized {
    pub body: Option<Vec<u8>>,
    #[expect(
        dead_code,
        reason = "the ported sanitizer reports why a request was refused; callers read only the body today"
    )]
    pub reason: Option<String>,
    #[expect(
        dead_code,
        reason = "the ported sanitizer reports whether prompt_cache_key was removed; callers read only the body today"
    )]
    pub prompt_cache_key_removed: bool,
    pub input_dependencies: Value,
}

pub struct RecoveryMetrics {
    pub original_bytes: i64,
    pub recovery_bytes: i64,
    pub retained_messages: i64,
    pub dropped_input_items: i64,
    pub prompt_cache_key_removed: bool,
}

fn empty_deps() -> Value {
    json!({"$object": "InputDependencies", "attrs": {"edges": [], "required": {"$set": []}}})
}

fn rejected(reason: &str) -> Sanitized {
    failed(reason.to_string(), false)
}

fn failed(reason: String, prompt_cache_key_removed: bool) -> Sanitized {
    Sanitized {
        body: None,
        reason: Some(reason),
        prompt_cache_key_removed,
        input_dependencies: empty_deps(),
    }
}

fn ok(body: Vec<u8>, prompt_cache_key_removed: bool, input_dependencies: Value) -> Sanitized {
    Sanitized {
        body: Some(body),
        reason: None,
        prompt_cache_key_removed,
        input_dependencies,
    }
}

/// `sanitize_responses_body(raw, degrade_encrypted_agents=False)`.
pub fn sanitize(raw: &[u8]) -> Sanitized {
    let Some(payload_value) = json::loads_finite(raw) else {
        return rejected("invalid_json");
    };
    let Some(payload) = entries_of(&payload_value) else {
        return rejected("request_not_object");
    };
    let prompt_cache_key_removed = dict_contains(&payload, "prompt_cache_key");
    let mut candidate = payload.clone();
    let store_normalized = !matches!(dict_get(&candidate, "store"), Some(Value::Bool(false)));
    set(&mut candidate, "store", Value::Bool(false));
    let provider_bindings = PROVIDER_BINDINGS
        .iter()
        .filter(|field| dict_contains(&candidate, field))
        .count();
    for field in PROVIDER_BINDINGS {
        dict_remove(&mut candidate, field);
    }

    let mut include_trimmed = false;
    if let Some(include) = dict_get(&candidate, "include")
        .cloned()
        .filter(|v| !v.is_null())
    {
        let Some(items) = as_list(&include) else {
            return rejected("invalid_include");
        };
        if !items.iter().all(is_str_value) {
            return rejected("invalid_include");
        }
        let trimmed: Vec<Value> = items
            .iter()
            .filter(|item| !str_equals(item, ENCRYPTED_INCLUDE))
            .cloned()
            .collect();
        include_trimmed = trimmed.len() != items.len();
        set(&mut candidate, "include", Value::Array(trimmed));
    }

    let mut metrics_any = false;
    let mut input_dependencies = empty_deps();
    match dict_get(&candidate, "input").cloned() {
        Some(raw_input) if string_points(&raw_input).is_some() => {
            if string_points(&raw_input).is_some_and(|points| points.is_empty()) {
                return rejected("empty_input");
            }
        }
        Some(raw_input) => {
            let Some(items) = as_list(&raw_input) else {
                return rejected("invalid_input");
            };
            match project_input(items.to_vec(), false) {
                Ok(out) => {
                    let parts = out.get("$tuple").and_then(|v| v.as_array());
                    let projected = parts
                        .and_then(|p| p.first())
                        .cloned()
                        .unwrap_or(Value::Null);
                    let metrics = parts.and_then(|p| p.get(1)).cloned().unwrap_or(Value::Null);
                    let deps = parts.and_then(|p| p.get(2)).cloned().unwrap_or(Value::Null);
                    set(&mut candidate, "input", projected);
                    if let Some(metrics_dict) = as_dict(&metrics) {
                        metrics_any = metrics_dict.entries().iter().any(|(_, v)| truthy(v));
                    }
                    input_dependencies = deps;
                }
                Err(error) => {
                    let reason = error
                        .message_of(errors::PROJECTION_REJECTED)
                        .map(str::to_string)
                        .unwrap_or_else(|| error.to_string());
                    return failed(reason, prompt_cache_key_removed);
                }
            }
        }
        None => return rejected("invalid_input"),
    }

    let changed = store_normalized
        || provider_bindings > 0
        || include_trimmed
        || metrics_any
        || !dicts_equal(&candidate, &payload);
    if !changed {
        return ok(raw.to_vec(), prompt_cache_key_removed, input_dependencies);
    }
    let encoded = match json::dumps(&dict_to_value(&candidate), false, false) {
        Ok(bytes) => bytes,
        Err(_) => {
            return failed("serialization_failed".to_string(), prompt_cache_key_removed);
        }
    };
    ok(encoded, prompt_cache_key_removed, input_dependencies)
}

/// `_budget`: bound a positive caller budget by the required compaction ratio.
pub fn budget_of(raw: &[u8], budget: i64) -> Option<i64> {
    if budget <= 0 {
        return None;
    }
    let half = (raw.len() as i64) / 2;
    Some(budget.min(half.max(1)))
}

struct Request {
    payload: Vec<(Value, Value)>,
    input_items: Vec<Value>,
    turn: CurrentTurn,
}

fn request(raw: &[u8], minimum_items: usize) -> Option<Request> {
    let decoded = json::loads(raw)?;
    let payload = entries_of(&decoded)?;
    let input = dict_get(&payload, "input")?;
    let items = as_list(input)?;
    if items.len() < minimum_items {
        return None;
    }
    let input_items: Vec<Value> = items.to_vec();
    let turn = items::current_turn(&input_items)?;
    Some(Request {
        payload,
        input_items,
        turn,
    })
}

fn none_tuple() -> Value {
    json!({"$tuple": [Value::Null, Value::Null]})
}

fn none() -> errors::Result<Value> {
    Ok(none_tuple())
}

fn recovery_tuple(body: &[u8], metrics: Map<String, Value>) -> Value {
    json!({"$tuple": [json::bytes_value(body), Value::Object(metrics)]})
}

/// `retry_disposition`: classify an upstream failure for bounded request-local recovery.
pub fn retry_disposition(code: i64, err_body: &[u8]) -> String {
    classify(code, err_body).unwrap_or_default().to_string()
}

fn classify(code: i64, err_body: &[u8]) -> Option<&'static str> {
    if matches!(code, 500 | 502 | 503 | 504 | 524) {
        return Some("full");
    }
    if code != 400 {
        return None;
    }
    let document = json::loads(err_body)?;
    let doc = as_dict(&document)?;
    let error = as_dict(doc.get("error")?)?;
    let error_type = error.get("type");
    let error_code = error.get("code");
    let message = error.get("message");
    if error.keys_equal(&["type", "code", "param", "message"])
        && deps::str_is(error_type, "invalid_request_error")
        && deps::str_is(error_code, "validation_error")
        && deps::str_is(error.get("param"), "")
        && message
            .and_then(string_points)
            .is_some_and(|points| capacity_message(&points))
    {
        return Some("capacity");
    }
    if deps::str_is(error_code, "response_failed") && error_type.is_some_and(is_nonempty_str) {
        return Some("full");
    }
    if deps::str_is(error_code, "invalid_prompt")
        && deps::str_is(error_type, "invalid_request_error")
        && message
            .and_then(string_points)
            .is_some_and(|points| starts_with_str(&points, "Request blocked."))
    {
        return Some("full");
    }
    None
}

fn starts_with_str(points: &[u32], text: &str) -> bool {
    let prefix: Vec<u32> = text.chars().map(u32::from).collect();
    points.len() >= prefix.len() && points[..prefix.len()] == prefix[..]
}

fn capacity_message(points: &[u32]) -> bool {
    const PREFIXES: [&str; 2] = [
        "Input is too long",
        "media inputs exceed the remaining encoded media budget after processing",
    ];
    let Some(rest) = PREFIXES.iter().find_map(|prefix| {
        starts_with_str(points, prefix).then(|| &points[prefix.chars().count()..])
    }) else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    const REQUEST_ID: &str = " (request id: ";
    if !starts_with_str(rest, REQUEST_ID) {
        return false;
    }
    let inner = &rest[REQUEST_ID.chars().count()..];
    if inner.last() != Some(&u32::from(')')) {
        return false;
    }
    let id = &inner[..inner.len() - 1];
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    id.iter().all(|&c| {
        c < 128
            && (char::from(c as u8).is_ascii_alphanumeric()
                || matches!(c, 0x2e | 0x5f | 0x3a | 0x2d))
    })
}

/// `is_exact_validation_error`.
pub fn is_exact_validation_error(status_code: i64, error_body: &[u8]) -> bool {
    if status_code != 400 {
        return false;
    }
    let payload = json::loads(error_body);
    let Some(dict) = payload
        .as_ref()
        .and_then(as_dict)
        .and_then(|doc| doc.get("error"))
        .and_then(as_dict)
    else {
        return false;
    };
    dict.keys_equal(&["message", "type", "param", "code"])
        && deps::str_is(
            dict.get("message"),
            "invalid request body: Invalid 'input': value did not match any expected variant",
        )
        && deps::str_is(dict.get("type"), "invalid_request_error")
        && deps::str_is(dict.get("param"), "")
        && deps::str_is(dict.get("code"), "validation_error")
}

/// `compact_request`: remove old input while retaining current instructions and dependencies.
pub fn compact_request(
    raw: &[u8],
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Value> {
    let Some(bounded_budget) = budget_of(raw, budget) else {
        return none();
    };
    let portable = sanitize(raw);
    let Some(body) = &portable.body else {
        return none();
    };
    let Some(req) = request(body, 2) else {
        return none();
    };
    let mut deps: Deps = deps::resolve(input_dependencies, &portable.input_dependencies);
    let prompt_removed = match prompt_cache_key_removed {
        Some(value) => value,
        None => json::loads(raw)
            .and_then(|v| entries_of(&v))
            .is_some_and(|entries| dict_contains(&entries, "prompt_cache_key")),
    };

    type Smallest = (Vec<u8>, Map<String, Value>, Vec<i64>);
    let mut smallest: Option<Smallest> = None;
    for start in 1..=req.turn.latest_user {
        let mut indices: Vec<i64> = Vec::new();
        for index in 0..req.input_items.len() as i64 {
            if index >= start
                || req.turn.retained.contains(&index)
                || deps.required()?.contains(&index)
            {
                indices.push(index);
            }
        }
        let index_set: BTreeSet<i64> = indices.iter().copied().collect();
        if !deps.allows(&index_set)? {
            continue;
        }
        if indices.len() >= req.input_items.len() {
            continue;
        }
        let retained: Vec<Value> = indices
            .iter()
            .map(|&index| req.input_items[index as usize].clone())
            .collect();
        let mut candidate = req.payload.clone();
        set(&mut candidate, "input", Value::Array(retained.clone()));
        let Ok(encoded) = json::dumps(&dict_to_value(&candidate), false, true) else {
            continue;
        };
        let Some(compact) = sanitize(&encoded).body else {
            continue;
        };
        let metrics = map_of(vec![
            ("original_bytes", json!(raw.len() as i64)),
            ("budget_bytes", json!(bounded_budget)),
            ("compact_bytes", json!(compact.len() as i64)),
            (
                "removed_inputs",
                json!((req.input_items.len() - retained.len()) as i64),
            ),
            ("retained_inputs", json!(retained.len() as i64)),
            ("prompt_cache_key_removed", Value::Bool(prompt_removed)),
        ]);
        if compact.len() as i64 <= bounded_budget {
            deps.retain(&indices);
            return Ok(recovery_tuple(&compact, metrics));
        }
        if (compact.len() as i64) < raw.len() as i64
            && smallest
                .as_ref()
                .is_none_or(|(best, _, _)| compact.len() < best.len())
        {
            smallest = Some((compact, metrics, indices));
        }
    }
    if let Some((compact, mut metrics, indices)) = smallest {
        metrics.insert("budget_met".to_string(), Value::Bool(false));
        deps.retain(&indices);
        return Ok(recovery_tuple(&compact, metrics));
    }
    none()
}

/// `build_recovery`: keep admitted current-turn semantics in one strictly smaller request.
pub fn build_recovery(
    raw: &[u8],
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<(Option<Vec<u8>>, Option<RecoveryMetrics>)> {
    Ok(
        match try_build(raw, budget, input_dependencies, prompt_cache_key_removed)? {
            Some((recovery, metrics)) => (Some(recovery), Some(metrics)),
            None => (None, None),
        },
    )
}

fn try_build(
    raw: &[u8],
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Option<(Vec<u8>, RecoveryMetrics)>> {
    if budget <= 0 {
        return Ok(None);
    }
    let portable = sanitize(raw);
    let Some(portable_body) = portable.body else {
        return Ok(None);
    };
    let (Some(original), Some(payload)) = (json::loads(raw), json::loads(&portable_body)) else {
        return Ok(None);
    };
    let (Some(original_entries), Some(payload_entries)) =
        (entries_of(&original), entries_of(&payload))
    else {
        return Ok(None);
    };
    let removed_cache_key = prompt_cache_key_removed
        .unwrap_or_else(|| dict_contains(&original_entries, "prompt_cache_key"));
    let (Some(original_items), Some(input_items)) = (
        dict_get(&original_entries, "input").and_then(as_list),
        dict_get(&payload_entries, "input").and_then(as_list),
    ) else {
        return Ok(None);
    };
    let mut deps = deps::resolve(input_dependencies, &portable.input_dependencies);
    let Some(turn) = items::current_turn(input_items) else {
        return Ok(None);
    };
    let required = deps.required()?;
    let retained_set: BTreeSet<i64> = turn.retained.union(required).copied().collect();
    let retained: Vec<i64> = retained_set.iter().copied().collect();
    if !deps.allows(&retained_set)? {
        return Ok(None);
    }
    let dialogue: Vec<Value> = retained
        .iter()
        .map(|&index| input_items[index as usize].clone())
        .collect();
    if dialogue.len() >= input_items.len() {
        return Ok(None);
    }
    let mut candidate = payload_entries.clone();
    set(&mut candidate, "input", Value::Array(dialogue.clone()));
    let Ok(encoded) = json::dumps(&dict_to_value(&candidate), false, true) else {
        return Ok(None);
    };
    let Some(recovery) = sanitize(&encoded).body else {
        return Ok(None);
    };
    if recovery.len() as i64 > budget || recovery.len() >= raw.len() {
        return Ok(None);
    }
    deps.retain(&retained);
    let mut retained_messages: i64 = 0;
    for item in &dialogue {
        let Some(entries) = entries_of(item) else {
            return Err(deps::attr_error(&deps::type_name(item), "get"));
        };
        if dict_get(&entries, "type").is_some_and(|v| str_equals(v, "message")) {
            retained_messages += 1;
        }
    }
    let metrics = RecoveryMetrics {
        original_bytes: raw.len() as i64,
        recovery_bytes: recovery.len() as i64,
        retained_messages,
        dropped_input_items: original_items.len() as i64 - dialogue.len() as i64,
        prompt_cache_key_removed: removed_cache_key,
    };
    Ok(Some((recovery, metrics)))
}

/// `recover_dialogue`: apply the shared current-turn recovery within the failure budget.
pub fn recover_dialogue(
    raw: &[u8],
    budget: i64,
    input_dependencies: Option<Value>,
    prompt_cache_key_removed: Option<bool>,
) -> errors::Result<Value> {
    let Some(bounded_budget) = budget_of(raw, budget) else {
        return none();
    };
    let (recovery, metrics) = build_recovery(
        raw,
        bounded_budget,
        input_dependencies,
        prompt_cache_key_removed,
    )?;
    let (Some(recovery), Some(metrics)) = (recovery, metrics) else {
        return none();
    };
    let out = map_of(vec![
        ("original_bytes", json!(metrics.original_bytes)),
        ("recovery_bytes", json!(metrics.recovery_bytes)),
        ("budget_bytes", json!(bounded_budget)),
        ("retained_messages", json!(metrics.retained_messages)),
        ("dropped_input_items", json!(metrics.dropped_input_items)),
        (
            "prompt_cache_key_removed",
            Value::Bool(metrics.prompt_cache_key_removed),
        ),
    ]);
    Ok(recovery_tuple(&recovery, out))
}
