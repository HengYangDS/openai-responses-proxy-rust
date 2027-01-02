//! Project an input sequence with one replay grammar and tool-relationship owner.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::{Map, Value, json};

use super::content::{
    empty_assistant_placeholder, project_assistant_text, project_input_content, reject,
};
use super::items::{Strategy, ToolRelationships, classify_input_item};
use super::values::{
    DictRef, as_dict, as_list, dict_eq, dict_from_map, int_value, is_nonempty_str, is_str_value,
    json_dumps_compact, str_equals, str_to_value, string_points,
};

mod outputs;

use outputs::{
    drop_local_tool_call, project_compaction_trigger, project_detached_delivery, project_output,
    project_tool_catalog,
};

const EMPTY_TOOL_OUTPUT_MARKER: &str = "[tool returned no textual output]";
const VALID_ROLES: &[&str] = &["user", "assistant", "developer", "system"];
const VALID_PHASES: &[&str] = &["commentary", "final_answer"];
const LOCAL_SHELL_STATUSES: &[&str] = &["completed", "in_progress", "incomplete"];
const LOCAL_SHELL_TIMEOUT_MAX: u128 = (1 << 64) - 1;
const LOCAL_SHELL_ACTION_FIELDS: &[&str] = &[
    "type",
    "command",
    "timeout_ms",
    "working_directory",
    "env",
    "user",
];
const MESSAGE_FIELDS: &[&str] = &[
    "type",
    "id",
    "status",
    "role",
    "content",
    "phase",
    "name",
    "internal_chat_message_metadata_passthrough",
];
const AGENT_FIELDS: &[&str] = &[
    "type",
    "id",
    "status",
    "author",
    "recipient",
    "phase",
    "content",
    "encrypted_content",
    "internal_chat_message_metadata_passthrough",
];
const CALL_FIELDS: &[&str] = &[
    "type",
    "id",
    "status",
    "call_id",
    "name",
    "namespace",
    "caller",
    "internal_chat_message_metadata_passthrough",
];
const OUTPUT_FIELDS: &[&str] = &[
    "type",
    "id",
    "status",
    "call_id",
    "name",
    "output",
    "caller",
    "encrypted_content",
    "internal_chat_message_metadata_passthrough",
];
const FUNCTION_OUTPUT_FIELDS: &[&str] = &[
    "type",
    "id",
    "status",
    "call_id",
    "name",
    "output",
    "caller",
    "encrypted_content",
    "internal_chat_message_metadata_passthrough",
    "namespace",
];
const TOOL_CATALOG_FIELDS: &[&str] = &["type", "id", "role", "tools"];
const LOCAL_TOOL_FIELDS: &[&str] = &[
    "type",
    "id",
    "call_id",
    "status",
    "action",
    "internal_chat_message_metadata_passthrough",
];

/// Refuse an item containing keys outside `allowed`, reporting `reason`.
pub fn unknown_fields(item: &DictRef<'_>, allowed: &[&str], reason: &str) -> errors::Result<()> {
    if item.keys_within(allowed) {
        Ok(())
    } else {
        reject(reason)
    }
}

/// Whether `value` is a string equal to one of `choices`.
#[must_use]
pub fn in_list(value: Option<&Value>, choices: &[&str]) -> bool {
    choices
        .iter()
        .any(|c| value.is_some_and(|v| str_equals(v, c)))
}

/// Whether a `caller` field is absent or a well-formed direct or program caller.
pub fn valid_caller(value: Option<&Value>) -> bool {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return true;
    };
    let Some(caller) = as_dict(value) else {
        return false;
    };
    let caller_type = caller.get("type");
    if caller_type.is_some_and(|v| str_equals(v, "direct")) {
        return caller.keys_equal(&["type"]);
    }
    caller_type.is_some_and(|v| str_equals(v, "program"))
        && caller.keys_equal(&["type", "caller_id"])
        && caller.get("caller_id").is_some_and(is_nonempty_str)
}

/// Whether a projected value is a dict equal to the original.
#[must_use]
pub fn same_dict(original: &DictRef<'_>, projected: &Value) -> bool {
    as_dict(projected).is_some_and(|p| dict_eq(original, &p))
}

/// One when the item carries an `id`, zero otherwise.
#[must_use]
pub fn count_id(item: &DictRef<'_>) -> i128 {
    i128::from(item.contains("id"))
}

/// Projection counters for one item content projection.
#[derive(Debug)]
pub struct ItemMetrics {
    changed: i128,
    item_ids: i128,
    encrypted_blocks: i128,
    omission_markers: i128,
    local_image_items: i128,
    empty_tool_outputs: i128,
}

impl ItemMetrics {
    /// Start item metrics for a projection with the given counters.
    #[must_use]
    pub fn new(changed: bool, item_ids: i128, encrypted: i128, markers: i128, local: i128) -> Self {
        Self {
            changed: i128::from(changed),
            item_ids,
            encrypted_blocks: encrypted,
            omission_markers: markers,
            local_image_items: local,
            empty_tool_outputs: 0,
        }
    }
}

#[derive(Default)]
struct Metrics {
    reasoning_items: i128,
    reference_items: i128,
    search_items: i128,
    item_ids: i128,
    encrypted_blocks: i128,
    omission_markers: i128,
    local_image_items: i128,
    empty_tool_outputs: i128,
    changed_items: i128,
}

impl Metrics {
    fn add(&mut self, m: ItemMetrics) {
        self.changed_items += m.changed;
        self.item_ids += m.item_ids;
        self.encrypted_blocks += m.encrypted_blocks;
        self.omission_markers += m.omission_markers;
        self.local_image_items += m.local_image_items;
        self.empty_tool_outputs += m.empty_tool_outputs;
    }

    fn to_value(&self) -> Value {
        let mut out = Map::new();
        for (key, value) in [
            ("reasoning_items", self.reasoning_items),
            ("reference_items", self.reference_items),
            ("search_items", self.search_items),
            ("item_ids", self.item_ids),
            ("encrypted_blocks", self.encrypted_blocks),
            ("omission_markers", self.omission_markers),
            ("local_image_items", self.local_image_items),
            ("empty_tool_outputs", self.empty_tool_outputs),
            ("changed_items", self.changed_items),
        ] {
            out.insert(key.to_string(), int_value(value));
        }
        Value::Object(out)
    }
}

fn project_message(item: &DictRef<'_>) -> errors::Result<(Option<Value>, ItemMetrics)> {
    unknown_fields(item, MESSAGE_FIELDS, "unknown_message_field")?;
    let role = item.get("role");
    let phase = item.get("phase").filter(|v| !v.is_null());
    if !role.is_some_and(is_str_value) || !in_list(role, VALID_ROLES) {
        return reject("invalid_message_role");
    }
    let is_assistant = role.is_some_and(|r| str_equals(r, "assistant"));
    if let Some(phase) = phase
        && (!is_assistant || !in_list(Some(phase), VALID_PHASES))
    {
        return reject("invalid_message_phase");
    }
    let content_value = item.get("content").unwrap_or(&Value::Null);
    let (content, changed, encrypted, markers, local_images) = if is_assistant {
        if empty_assistant_placeholder(content_value) {
            return Ok((None, ItemMetrics::new(true, count_id(item), 0, 0, 0)));
        }
        let text = project_assistant_text(content_value, false, 0)?;
        (
            str_to_value(&text.text),
            text.changed,
            text.encrypted,
            text.markers,
            0,
        )
    } else {
        let content = project_input_content(content_value, true, false, 0)?;
        (
            content.projected,
            content.changed,
            content.encrypted,
            content.markers,
            content.local_images,
        )
    };
    let mut projected = Map::new();
    projected.insert("type".into(), json!("message"));
    projected.insert("role".into(), role.cloned().unwrap_or(Value::Null));
    projected.insert("content".into(), content);
    if let Some(phase) = phase {
        projected.insert("phase".into(), phase.clone());
    }
    let projected_value = Value::Object(projected);
    let changed = changed || !same_dict(item, &projected_value);
    Ok((
        Some(projected_value),
        ItemMetrics::new(changed, count_id(item), encrypted, markers, local_images),
    ))
}

fn agent_ciphertext(item: &DictRef<'_>) -> errors::Result<i128> {
    let mut ciphertext: Vec<&Value> = Vec::new();
    if let Some(value) = item.get("encrypted_content") {
        ciphertext.push(value);
    }
    if let Some(blocks) = item.get("content").and_then(as_list) {
        for block in blocks {
            if let Some(typed) = as_dict(block)
                && typed
                    .get("type")
                    .is_some_and(|t| str_equals(t, "encrypted_content"))
            {
                if !typed.keys_equal(&["type", "encrypted_content"]) {
                    return reject("invalid_encrypted_content");
                }
                ciphertext.push(typed.get("encrypted_content").unwrap_or(&Value::Null));
            }
        }
    }
    if ciphertext.iter().any(|v| !is_nonempty_str(v)) {
        return reject("invalid_encrypted_content");
    }
    Ok(ciphertext.len() as i128)
}

fn project_agent_message(
    item: &DictRef<'_>,
    degrade_encrypted: bool,
) -> errors::Result<(Value, ItemMetrics)> {
    unknown_fields(item, AGENT_FIELDS, "unknown_agent_message_field")?;
    let author = item.get("author");
    let recipient = item.get("recipient");
    let default_phase = Value::String("commentary".to_string());
    let phase = item.get("phase").unwrap_or(&default_phase);
    if !author.is_some_and(is_nonempty_str) || !recipient.is_some_and(is_nonempty_str) {
        return reject("invalid_agent_message");
    }
    if !in_list(Some(phase), VALID_PHASES) {
        return reject("invalid_agent_phase");
    }
    let ciphertext = agent_ciphertext(item)?;
    let root_ciphertext = i64::from(item.contains("encrypted_content"));
    let content_value = item.get("content").unwrap_or(&Value::Null);
    let content = project_assistant_text(content_value, true, root_ciphertext)?;
    if ciphertext > 0 && !degrade_encrypted {
        let entries = item
            .entries()
            .into_iter()
            .filter(|(k, _)| {
                !str_equals(k, "internal_chat_message_metadata_passthrough")
                    && !str_equals(k, "status")
            })
            .map(|(k, v)| (k, v.clone()))
            .collect::<Vec<_>>();
        let native = if entries.iter().all(|(k, _)| string_points(k).is_some()) {
            let map: Map<String, Value> = entries
                .into_iter()
                .filter_map(|(k, v)| string_points(&k).map(|p| (p, v)))
                .map(|(p, v)| {
                    (
                        p.iter()
                            .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
                            .collect(),
                        v,
                    )
                })
                .collect();
            dict_from_map(map)
        } else {
            let pairs: Vec<Value> = entries.into_iter().map(|(k, v)| json!([k, v])).collect();
            json!({"$dict": pairs})
        };
        let changed = !same_dict(item, &native);
        return Ok((native, ItemMetrics::new(changed, 0, 0, 0, 0)));
    }
    let mut header = Map::new();
    header.insert("type".into(), json!("agent_message"));
    header.insert("author".into(), author.cloned().unwrap_or(Value::Null));
    header.insert(
        "recipient".into(),
        recipient.cloned().unwrap_or(Value::Null),
    );
    let mut text = json_dumps_compact(&Value::Object(header));
    text.push(u32::from('\n'));
    text.extend(content.text);
    let mut projected = Map::new();
    projected.insert("type".into(), json!("message"));
    projected.insert("role".into(), json!("assistant"));
    projected.insert("phase".into(), phase.clone());
    projected.insert("content".into(), str_to_value(&text));
    Ok((
        Value::Object(projected),
        ItemMetrics::new(true, count_id(item), content.encrypted, content.markers, 0),
    ))
}

fn project_call(
    item: &DictRef<'_>,
    relationships: &mut ToolRelationships,
) -> errors::Result<(Value, ItemMetrics)> {
    let item_type = item.get("type").cloned().unwrap_or(Value::Null);
    let is_function = str_equals(&item_type, "function_call");
    let argument_field = if is_function { "arguments" } else { "input" };
    let mut allowed = CALL_FIELDS.to_vec();
    allowed.push(argument_field);
    if is_function {
        allowed.push("encrypted_function_args");
    }
    unknown_fields(item, &allowed, "unknown_call_field")?;
    let call_id = item.get("call_id");
    let name = item.get("name");
    let argument = item.get(argument_field);
    let namespace = item.get("namespace").filter(|v| !v.is_null());
    let caller = item.get("caller").filter(|v| !v.is_null());
    if !relationships.observe_item(item).is_empty() {
        return reject("invalid_call_id");
    }
    if !name.is_some_and(is_nonempty_str) || !argument.is_some_and(is_str_value) {
        return reject("invalid_call");
    }
    if let Some(namespace) = namespace
        && !is_nonempty_str(namespace)
    {
        return reject("invalid_namespace");
    }
    if !valid_caller(caller) {
        return reject("invalid_caller");
    }
    let has_encrypted_args = item.contains("encrypted_function_args");
    if has_encrypted_args {
        let valid = item
            .get("encrypted_function_args")
            .and_then(as_list)
            .is_some_and(|list| list.iter().all(is_nonempty_str));
        if !valid {
            return reject("invalid_encrypted_function_args");
        }
    }
    let mut projected = Map::new();
    projected.insert("type".into(), item_type);
    projected.insert("call_id".into(), call_id.cloned().unwrap_or(Value::Null));
    projected.insert("name".into(), name.cloned().unwrap_or(Value::Null));
    projected.insert(
        argument_field.into(),
        argument.cloned().unwrap_or(Value::Null),
    );
    if let Some(namespace) = namespace {
        projected.insert("namespace".into(), namespace.clone());
    }
    if let Some(caller) = caller {
        projected.insert("caller".into(), caller.clone());
    }
    if has_encrypted_args {
        projected.insert(
            "encrypted_function_args".into(),
            item.get("encrypted_function_args")
                .cloned()
                .unwrap_or(Value::Null),
        );
    }
    let projected_value = Value::Object(projected);
    let changed = !same_dict(item, &projected_value);
    Ok((
        projected_value,
        ItemMetrics::new(changed, count_id(item), 0, 0, 0),
    ))
}

/// Project input items, degrading encrypted agent messages when `degrade_encrypted_agents` is true.
pub fn project_input(items: Vec<Value>, degrade_encrypted_agents: bool) -> errors::Result<Value> {
    let mut relationships = ToolRelationships::new();
    let mut projected: Vec<Value> = Vec::new();
    let mut metrics = Metrics::default();
    let item_count = items.len();
    for raw_item in &items {
        let Some(item) = as_dict(raw_item) else {
            return reject("invalid_item");
        };
        let Some(policy) = classify_input_item(&item) else {
            return reject("unknown_item_type");
        };
        let strategy = policy.projection;
        let projection = match strategy {
            Strategy::DropReasoning
            | Strategy::DropReference
            | Strategy::DropSearch
            | Strategy::DropAuxiliary => {
                let issue = relationships.observe_item(&item);
                if !issue.is_empty() {
                    return reject(issue);
                }
                metrics.reasoning_items += i128::from(strategy == Strategy::DropReasoning);
                metrics.reference_items += i128::from(strategy == Strategy::DropReference);
                metrics.search_items += i128::from(strategy == Strategy::DropSearch);
                metrics.item_ids += count_id(&item);
                continue;
            }
            Strategy::DropLocalTool => (None, drop_local_tool_call(&item, &mut relationships)?),
            Strategy::Message => project_message(&item)?,
            Strategy::AgentMessage => {
                let (value, m) = project_agent_message(&item, degrade_encrypted_agents)?;
                (Some(value), m)
            }
            Strategy::Call => {
                let (value, m) = project_call(&item, &mut relationships)?;
                (Some(value), m)
            }
            Strategy::Output
                if relationships.call_type(item.get("call_id")) == Some("local_shell_call") =>
            {
                let (_value, mut m) = project_output(&item, &mut relationships)?;
                m.changed = 1;
                (None, m)
            }
            Strategy::DetachedDelivery => {
                let (value, m) = project_detached_delivery(&item, &mut relationships)?;
                (Some(value), m)
            }
            Strategy::Output => {
                let (value, m) = project_output(&item, &mut relationships)?;
                (Some(value), m)
            }
            Strategy::CompactionTrigger => {
                let (value, m) = project_compaction_trigger(&item)?;
                (Some(value), m)
            }
            Strategy::ToolCatalog => {
                let (value, m) = project_tool_catalog(&item)?;
                (Some(value), m)
            }
            Strategy::SchemaDrift => return reject("schema_drift"),
        };
        let (value, item_metrics) = projection;
        if let Some(value) = value {
            relationships.record_projection(&item, projected.len() as i64);
            projected.push(value);
        }
        metrics.add(item_metrics);
    }
    if relationships.has_pending_call("local_shell_call") {
        return reject("incomplete_local_shell_pair");
    }
    if projected.is_empty() && item_count > 0 {
        return reject("empty_portable_input");
    }
    Ok(
        openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![
            Value::Array(projected),
            metrics.to_value(),
            relationships.input_dependencies(),
        ]),
    )
}
