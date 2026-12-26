//! Tool-output, delivery and auxiliary projections for the replay input grammar.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::super::content::{
    is_empty_text_content, project_assistant_text, project_input_content, reject,
};
use super::super::items::ToolRelationships;
use super::super::values::{
    DictRef, as_dict, as_list, dict_value, is_nonempty_str, is_str_value, json_dumps_compact,
    str_equals, str_to_value,
};
use super::{
    EMPTY_TOOL_OUTPUT_MARKER, FUNCTION_OUTPUT_FIELDS, ItemMetrics, LOCAL_SHELL_ACTION_FIELDS,
    LOCAL_SHELL_STATUSES, LOCAL_SHELL_TIMEOUT_MAX, LOCAL_TOOL_FIELDS, OUTPUT_FIELDS,
    TOOL_CATALOG_FIELDS, count_id, in_list, same_dict, unknown_fields, valid_caller,
};

/// Whether an encoded integer lies in `0..=2**64-1`; booleans and floats are not integers.
fn timeout_in_range(value: &Value) -> bool {
    match value {
        Value::Bool(_) => false,
        Value::Number(n) if !n.is_f64() => n
            .as_i64()
            .map(|i| i >= 0)
            .or_else(|| n.as_u64().map(|_| true))
            .unwrap_or(false),
        Value::Object(o) if o.len() == 1 && o.contains_key("$int") => {
            let Some(text) = o.get("$int").and_then(Value::as_str) else {
                return false;
            };
            let text = text.strip_prefix('+').unwrap_or(text);
            if let Some(rest) = text.strip_prefix('-') {
                return rest.chars().all(|c| c == '0');
            }
            let digits = text.trim_start_matches('0');
            if digits.len() > 20 {
                return false;
            }
            digits
                .parse::<u128>()
                .is_ok_and(|v| v <= LOCAL_SHELL_TIMEOUT_MAX)
        }
        _ => false,
    }
}

pub(super) fn drop_local_tool_call(
    item: &DictRef<'_>,
    relationships: &mut ToolRelationships,
) -> errors::Result<ItemMetrics> {
    unknown_fields(item, LOCAL_TOOL_FIELDS, "unknown_local_shell_call_field")?;
    let status = item.get("status");
    let action = item.get("action");
    if !relationships.observe_item(item).is_empty() {
        return reject("invalid_call_id");
    }
    let Some(action) = action.and_then(as_dict) else {
        return reject("invalid_local_shell_call");
    };
    if !in_list(status, LOCAL_SHELL_STATUSES) {
        return reject("invalid_local_shell_call");
    }
    if !action.keys_within(LOCAL_SHELL_ACTION_FIELDS)
        || !action.get("type").is_some_and(|t| str_equals(t, "exec"))
    {
        return reject("invalid_local_shell_call");
    }
    let commands_ok = action
        .get("command")
        .and_then(as_list)
        .is_some_and(|list| !list.is_empty() && list.iter().all(is_nonempty_str));
    if !commands_ok {
        return reject("invalid_local_shell_call");
    }
    if let Some(timeout) = action.get("timeout_ms").filter(|v| !v.is_null())
        && !timeout_in_range(timeout)
    {
        return reject("invalid_local_shell_call");
    }
    for field in ["working_directory", "user"] {
        if let Some(value) = action.get(field).filter(|v| !v.is_null())
            && !is_str_value(value)
        {
            return reject("invalid_local_shell_call");
        }
    }
    if let Some(env) = action.get("env").filter(|v| !v.is_null()) {
        let valid = as_dict(env).is_some_and(|d| {
            d.entries()
                .iter()
                .all(|(k, v)| is_str_value(k) && is_str_value(v))
        });
        if !valid {
            return reject("invalid_local_shell_call");
        }
    }
    Ok(ItemMetrics::new(true, count_id(item), 0, 0, 0))
}

fn delivery_message(header: &Value, output: &[u32]) -> Value {
    let mut text = json_dumps_compact(header);
    text.push(u32::from('\n'));
    text.extend_from_slice(output);
    let mut projected = Map::new();
    projected.insert("type".into(), json!("message"));
    projected.insert("role".into(), json!("assistant"));
    projected.insert("phase".into(), json!("commentary"));
    projected.insert("content".into(), str_to_value(&text));
    Value::Object(projected)
}

pub(super) fn project_output(
    item: &DictRef<'_>,
    relationships: &mut ToolRelationships,
) -> errors::Result<(Value, ItemMetrics)> {
    let item_type = item.get("type").cloned().unwrap_or(Value::Null);
    let is_function = str_equals(&item_type, "function_call_output");
    let allowed = if is_function {
        FUNCTION_OUTPUT_FIELDS
    } else {
        OUTPUT_FIELDS
    };
    unknown_fields(item, allowed, "unknown_output_field")?;
    let call_id = item.get("call_id");
    let caller = item.get("caller").filter(|v| !v.is_null());
    let issue = relationships.observe_item(item);
    if !issue.is_empty() {
        let reason = match issue {
            "missing_call_id" | "output_before_call" => "orphan_output",
            "mismatched_output_type" => "mismatched_output",
            other => other,
        };
        return reject(reason);
    }
    if !valid_caller(caller) {
        return reject("invalid_caller");
    }
    let raw_output = item.get("output");
    let has_root = item.contains("encrypted_content");
    if has_root && !item.get("encrypted_content").is_some_and(is_nonempty_str) {
        return reject("invalid_encrypted_content");
    }
    let root_ciphertext = i64::from(has_root);
    let empty_tool_outputs = i128::from(
        !has_root
            && (raw_output.is_some_and(|v| str_equals(v, ""))
                || raw_output.is_some_and(is_empty_text_content)),
    );
    let (output, changed, encrypted, markers, local_images) = if empty_tool_outputs != 0 {
        (
            Value::String(EMPTY_TOOL_OUTPUT_MARKER.to_string()),
            true,
            0,
            0,
            0,
        )
    } else {
        let content = project_input_content(
            raw_output.unwrap_or(&Value::Null),
            true,
            true,
            root_ciphertext,
        )?;
        (
            content.projected,
            content.changed,
            content.encrypted,
            content.markers,
            content.local_images,
        )
    };
    let mut projected = Map::new();
    projected.insert("type".into(), item_type);
    projected.insert("call_id".into(), call_id.cloned().unwrap_or(Value::Null));
    projected.insert("output".into(), output.clone());
    if let Some(caller) = caller {
        projected.insert("caller".into(), caller.clone());
    }
    let mut projected_value = Value::Object(projected);
    if relationships.is_delivery(item.get("id")) {
        let text = project_assistant_text(&output, false, 0)?;
        let mut header = Map::new();
        header.insert("type".into(), json!("tool_delivery"));
        header.insert("call_id".into(), call_id.cloned().unwrap_or(Value::Null));
        header.insert(
            "name".into(),
            item.get("name").cloned().unwrap_or(Value::Null),
        );
        if let Some(caller) = caller {
            header.insert("caller".into(), caller.clone());
        }
        projected_value = delivery_message(&Value::Object(header), &text.text);
    }
    let changed = changed || !same_dict(item, &projected_value);
    let mut metrics = ItemMetrics::new(changed, count_id(item), encrypted, markers, local_images);
    metrics.empty_tool_outputs = empty_tool_outputs;
    Ok((projected_value, metrics))
}

pub(super) fn project_detached_delivery(
    item: &DictRef<'_>,
    relationships: &mut ToolRelationships,
) -> errors::Result<(Value, ItemMetrics)> {
    let issue = relationships.observe_item(item);
    if !issue.is_empty() {
        return reject(issue);
    }
    let output = project_assistant_text(item.get("output").unwrap_or(&Value::Null), false, 0)?;
    let mut header = Map::new();
    header.insert("type".into(), json!("tool_delivery"));
    header.insert(
        "name".into(),
        item.get("name").cloned().unwrap_or(Value::Null),
    );
    header.insert(
        "namespace".into(),
        item.get("namespace").cloned().unwrap_or(Value::Null),
    );
    let value = delivery_message(&Value::Object(header), &output.text);
    Ok((
        value,
        ItemMetrics::new(true, 1, output.encrypted, output.markers, 0),
    ))
}

pub(super) fn project_compaction_trigger(
    item: &DictRef<'_>,
) -> errors::Result<(Value, ItemMetrics)> {
    unknown_fields(item, &["type"], "unknown_compaction_trigger_field")?;
    Ok((
        json!({"type": "compaction_trigger"}),
        ItemMetrics::new(false, 0, 0, 0, 0),
    ))
}

pub(super) fn project_tool_catalog(item: &DictRef<'_>) -> errors::Result<(Value, ItemMetrics)> {
    unknown_fields(item, TOOL_CATALOG_FIELDS, "unknown_additional_tools_field")?;
    let role = item.get("role");
    let tools = item.get("tools").and_then(as_list);
    let tools_ok = tools.is_some_and(|list| {
        list.iter()
            .all(|tool| as_dict(tool).is_some_and(|d| !d.is_empty()))
    });
    let id_ok = !item.contains("id") || item.get("id").is_some_and(is_nonempty_str);
    if !role.is_some_and(is_nonempty_str) || !tools_ok || !id_ok {
        return reject("invalid_additional_tools");
    }
    Ok((dict_value(item), ItemMetrics::new(false, 0, 0, 0, 0)))
}
