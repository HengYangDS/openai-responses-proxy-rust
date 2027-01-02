//! Own Responses item classification and ordered tool relationships.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::values::{DictRef, as_dict, is_nonempty_str, str_equals, string_points};

/// How the projection treats one input item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Strategy {
    /// Project a user or assistant message.
    Message,
    /// Project an agent message.
    AgentMessage,
    /// Keep a tool call that may pair with an output.
    Call,
    /// Project a tool output that may pair with a call.
    Output,
    /// Keep a detached delivery item.
    DetachedDelivery,
    /// Keep the tool catalog item.
    ToolCatalog,
    /// Keep the compaction trigger item.
    CompactionTrigger,
    /// Drop reasoning items.
    DropReasoning,
    /// Drop reference items.
    DropReference,
    /// Drop search result items.
    DropSearch,
    /// Drop auxiliary items.
    DropAuxiliary,
    /// Drop local tool items.
    DropLocalTool,
    /// Reject an item whose schema drifted from the accepted shape.
    SchemaDrift,
}

/// The projection decision for one input item.
#[derive(Clone, Copy, Debug)]
pub struct ItemPolicy {
    /// The projection strategy.
    pub projection: Strategy,
    /// The call or output type this item pairs with, if any.
    pub paired_output: Option<&'static str>,
    /// The call argument field name, if any.
    pub argument_field: Option<&'static str>,
}

const fn policy(
    projection: Strategy,
    paired_output: Option<&'static str>,
    argument_field: Option<&'static str>,
) -> ItemPolicy {
    ItemPolicy {
        projection,
        paired_output,
        argument_field,
    }
}

/// `ITEM_POLICIES` in insertion order.
pub const POLICIES: &[(&str, ItemPolicy)] = &[
    ("message", policy(Strategy::Message, None, None)),
    ("agent_message", policy(Strategy::AgentMessage, None, None)),
    (
        "additional_tools",
        policy(Strategy::ToolCatalog, None, None),
    ),
    ("reasoning", policy(Strategy::DropReasoning, None, None)),
    (
        "item_reference",
        policy(Strategy::DropReference, None, None),
    ),
    ("compaction", policy(Strategy::DropReference, None, None)),
    (
        "context_compaction",
        policy(Strategy::DropReference, None, None),
    ),
    ("web_search_call", policy(Strategy::DropSearch, None, None)),
    (
        "tool_search_call",
        policy(Strategy::DropSearch, Some("tool_search_output"), None),
    ),
    (
        "tool_search_output",
        policy(Strategy::DropSearch, None, None),
    ),
    (
        "image_generation_call",
        policy(Strategy::DropAuxiliary, None, None),
    ),
    (
        "local_shell_call",
        policy(Strategy::DropLocalTool, Some("function_call_output"), None),
    ),
    (
        "function_call",
        policy(
            Strategy::Call,
            Some("function_call_output"),
            Some("arguments"),
        ),
    ),
    ("function_call_output", policy(Strategy::Output, None, None)),
    (
        "custom_tool_call",
        policy(
            Strategy::Call,
            Some("custom_tool_call_output"),
            Some("input"),
        ),
    ),
    (
        "custom_tool_call_output",
        policy(Strategy::Output, None, None),
    ),
    (
        "compaction_trigger",
        policy(Strategy::CompactionTrigger, None, None),
    ),
    (
        "apply_patch_call",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "apply_patch_call_output",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "code_interpreter_call",
        policy(Strategy::SchemaDrift, None, None),
    ),
    ("computer_call", policy(Strategy::SchemaDrift, None, None)),
    (
        "computer_call_output",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "file_search_call",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "local_shell_call_output",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "mcp_approval_request",
        policy(Strategy::SchemaDrift, None, None),
    ),
    (
        "mcp_approval_response",
        policy(Strategy::SchemaDrift, None, None),
    ),
    ("mcp_call", policy(Strategy::SchemaDrift, None, None)),
    ("mcp_list_tools", policy(Strategy::SchemaDrift, None, None)),
    ("program", policy(Strategy::SchemaDrift, None, None)),
    ("program_output", policy(Strategy::SchemaDrift, None, None)),
    ("shell_call", policy(Strategy::SchemaDrift, None, None)),
    (
        "shell_call_output",
        policy(Strategy::SchemaDrift, None, None),
    ),
];

const PAIRED_OUTPUTS: &[&str] = &[
    "tool_search_output",
    "function_call_output",
    "custom_tool_call_output",
];

const DETACHED_DELIVERY_FIELDS: &[&str] = &[
    "type",
    "id",
    "name",
    "namespace",
    "output",
    "internal_chat_message_metadata_passthrough",
];

fn table_policy(key: &str) -> Option<(&'static str, ItemPolicy)> {
    POLICIES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(name, p)| (*name, *p))
}

fn policy_for(item_type: &Value) -> Option<(&'static str, ItemPolicy)> {
    let points = string_points(item_type)?;
    let text: String = points
        .iter()
        .map(|&c| char::from_u32(c).filter(char::is_ascii))
        .collect::<Option<String>>()?;
    table_policy(&text)
}

/// `classify_item`: the policy for a recognized string item type.
#[must_use]
pub fn classify_item(item_type: &Value) -> Option<ItemPolicy> {
    policy_for(item_type).map(|(_, p)| p)
}

const DETACHED_DELIVERY_POLICY: ItemPolicy = policy(Strategy::DetachedDelivery, None, None);

/// `classify_input_item`: the optional message type and standalone delivery shape.
#[must_use]
pub fn classify_input_item(item: &DictRef<'_>) -> Option<ItemPolicy> {
    if let Some(item_type) = item.get("type") {
        if str_equals(item_type, "function_call_output") && !item.contains("call_id") {
            return Some(DETACHED_DELIVERY_POLICY);
        }
        return classify_item(item_type);
    }
    table_policy("message").map(|(_, p)| p)
}

/// `is_current_turn_control`.
#[must_use]
pub fn is_current_turn_control(value: &Value) -> bool {
    let Some(dict) = as_dict(value) else {
        return false;
    };
    classify_input_item(&dict).is_some_and(|p| {
        matches!(
            p.projection,
            Strategy::ToolCatalog | Strategy::CompactionTrigger
        )
    })
}

/// `CurrentTurn`.
#[derive(Debug)]
pub struct CurrentTurn {
    /// Position of the latest user message.
    pub latest_user: i64,
    /// Positions of items retained for the current turn.
    pub retained: std::collections::BTreeSet<i64>,
}

/// `current_turn`: bind the latest user boundary to required instructions and live input.
#[must_use]
pub fn current_turn(items: &[Value]) -> Option<CurrentTurn> {
    let mut latest_system: Option<i64> = None;
    let mut latest_developer: Option<i64> = None;
    let mut latest_user: Option<i64> = None;
    for (index, item) in items.iter().enumerate() {
        let Some(dict) = as_dict(item) else {
            continue;
        };
        if !dict.get("type").is_some_and(|t| str_equals(t, "message")) {
            continue;
        }
        let Some(role) = dict.get("role") else {
            continue;
        };
        let index = index as i64;
        if str_equals(role, "system") {
            latest_system = Some(index);
        } else if str_equals(role, "developer") {
            latest_developer = Some(index);
        } else if str_equals(role, "user") {
            latest_user = Some(index);
        }
    }
    let latest_user = latest_user?;
    let mut retained = std::collections::BTreeSet::new();
    for value in [latest_system, latest_developer, Some(latest_user)]
        .into_iter()
        .flatten()
    {
        retained.insert(value);
    }
    for index in latest_user..items.len() as i64 {
        retained.insert(index);
    }
    for (index, item) in items.iter().enumerate() {
        if is_required_current_turn_item(item) {
            retained.insert(index as i64);
        }
    }
    Some(CurrentTurn {
        latest_user,
        retained,
    })
}

/// `is_required_current_turn_item`.
#[must_use]
pub fn is_required_current_turn_item(value: &Value) -> bool {
    let Some(dict) = as_dict(value) else {
        return false;
    };
    classify_input_item(&dict).is_some_and(|p| {
        matches!(
            p.projection,
            Strategy::ToolCatalog | Strategy::CompactionTrigger | Strategy::AgentMessage
        )
    })
}

fn is_required_item(item: &DictRef<'_>) -> bool {
    classify_input_item(item).is_some_and(|p| {
        matches!(
            p.projection,
            Strategy::ToolCatalog | Strategy::CompactionTrigger | Strategy::AgentMessage
        )
    })
}

/// `item_types`: the recognized item kinds as a frozenset.
#[must_use]
pub fn item_types() -> Value {
    let mut keys: Vec<&str> = POLICIES.iter().map(|(name, _)| *name).collect();
    keys.sort_unstable();
    json!({"$set": keys})
}

/// `call_argument_fields`: call argument fields in policy order.
#[must_use]
pub fn call_argument_fields() -> Value {
    let mut out = Map::new();
    for (name, p) in POLICIES {
        if let Some(field) = p.argument_field {
            out.insert((*name).to_string(), Value::String(field.to_string()));
        }
    }
    Value::Object(out)
}

fn str_points(value: Option<&Value>) -> Option<Vec<u32>> {
    value.and_then(string_points)
}

fn nonempty_points(value: Option<&Value>) -> Option<Vec<u32>> {
    value.and_then(string_points).filter(|p| !p.is_empty())
}

/// Ordered tool call and output relationships for one input list.
#[derive(Default, Debug)]
pub struct ToolRelationships {
    calls: HashMap<Vec<u32>, &'static str>,
    call_names: HashMap<Vec<u32>, Vec<u32>>,
    outputs: HashSet<Vec<u32>>,
    output_ids: HashSet<Vec<u32>>,
    delivery_ids: HashSet<Vec<u32>>,
    flags: HashSet<&'static str>,
    call_positions: HashMap<Vec<u32>, i64>,
    /// Pairs of `(output position, call position)`.
    pub edges: Vec<(i64, i64)>,
    /// Positions that must be retained for the current turn.
    pub required: HashSet<i64>,
}

impl ToolRelationships {
    /// An empty relationship set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `record_projection`.
    pub fn record_projection(&mut self, item: &DictRef<'_>, position: i64) {
        let policy = classify_input_item(item);
        if let (Some(policy), Some(call_id)) = (policy, str_points(item.get("call_id"))) {
            if policy.projection == Strategy::Call {
                self.call_positions.insert(call_id, position);
            } else if policy.projection == Strategy::Output
                && let Some(&call_position) = self.call_positions.get(&call_id)
            {
                self.edges.push((position, call_position));
            }
        }
        if is_required_item(item) {
            self.required.insert(position);
        }
    }

    /// `observe_item`.
    pub fn observe_item(&mut self, item: &DictRef<'_>) -> &'static str {
        let policy = classify_input_item(item);
        if policy.is_some_and(|p| p.projection == Strategy::DetachedDelivery) {
            if !item.keys_within(DETACHED_DELIVERY_FIELDS) {
                return "unknown_detached_delivery_field";
            }
            let item_id = nonempty_points(item.get("id"));
            let complete = ["name", "namespace", "output"]
                .iter()
                .all(|field| item.get(field).is_some_and(is_nonempty_str));
            let Some(item_id) = item_id.filter(|_| complete) else {
                return "invalid_detached_delivery";
            };
            if self.output_ids.contains(&item_id) {
                self.flags.insert("duplicate_outputs");
                return "duplicate_output";
            }
            self.output_ids.insert(item_id);
            return "";
        }
        let default_type = Value::String("message".to_string());
        let item_type = item.get("type").unwrap_or(&default_type);
        self.observe_pair(
            item_type,
            item.get("call_id"),
            item.get("name"),
            item.get("id"),
        )
    }

    fn observe_pair(
        &mut self,
        item_type: &Value,
        call_id: Option<&Value>,
        name: Option<&Value>,
        item_id: Option<&Value>,
    ) -> &'static str {
        let Some((type_name, policy)) = policy_for(item_type) else {
            return "";
        };
        if policy.paired_output.is_none() && !PAIRED_OUTPUTS.contains(&type_name) {
            return "";
        }
        let Some(call_id) = nonempty_points(call_id) else {
            self.flags.insert("missing_call_ids");
            return "missing_call_id";
        };
        if policy.paired_output.is_some() {
            if self.calls.contains_key(&call_id) {
                self.flags.insert("duplicate_calls");
                return "duplicate_call";
            }
            self.calls.insert(call_id.clone(), type_name);
            if let Some(name) = nonempty_points(name) {
                self.call_names.insert(call_id, name);
            }
            return "";
        }
        let duplicate = self.outputs.contains(&call_id);
        self.outputs.insert(call_id.clone());
        let Some(&call) = self.calls.get(&call_id) else {
            self.flags.insert("outputs_before_calls");
            return "output_before_call";
        };
        if table_policy(call).and_then(|(_, p)| p.paired_output) != Some(type_name) {
            self.flags.insert("mismatched_output_types");
            return "mismatched_output_type";
        }
        if let Some(points) = str_points(item_id)
            && self.output_ids.contains(&points)
        {
            self.flags.insert("duplicate_outputs");
            return "duplicate_output";
        }
        if duplicate && !self.admit_delivery(&call_id, name, item_id) {
            self.flags.insert("duplicate_outputs");
            return "duplicate_output";
        }
        if let Some(points) = nonempty_points(item_id) {
            self.output_ids.insert(points);
        }
        self.flags.insert("matched_pairs");
        ""
    }

    fn admit_delivery(
        &mut self,
        call_id: &[u32],
        name: Option<&Value>,
        item_id: Option<&Value>,
    ) -> bool {
        let is_deliverable = self
            .calls
            .get(call_id)
            .is_some_and(|kind| matches!(*kind, "function_call" | "custom_tool_call"));
        let name = str_points(name);
        let item_id = nonempty_points(item_id);
        let (Some(name), Some(item_id)) = (name, item_id) else {
            return false;
        };
        if is_deliverable
            && self.call_names.get(call_id) == Some(&name)
            && !self.output_ids.contains(&item_id)
        {
            self.delivery_ids.insert(item_id);
            return true;
        }
        false
    }

    /// `is_delivery`.
    #[must_use]
    pub fn is_delivery(&self, item_id: Option<&Value>) -> bool {
        str_points(item_id).is_some_and(|points| self.delivery_ids.contains(&points))
    }

    /// `call_type`.
    #[must_use]
    pub fn call_type(&self, call_id: Option<&Value>) -> Option<&'static str> {
        str_points(call_id).and_then(|points| self.calls.get(&points).copied())
    }

    /// `has_pending_call`.
    #[must_use]
    pub fn has_pending_call(&self, item_type: &str) -> bool {
        self.calls
            .iter()
            .any(|(call_id, kind)| *kind == item_type && !self.outputs.contains(call_id))
    }

    /// `diagnostic_flags`: content-free facts, including currently unmatched identities.
    #[must_use]
    pub fn diagnostic_flags(&self) -> HashSet<&'static str> {
        let mut flags = self.flags.clone();
        if !self.calls.keys().all(|call| self.outputs.contains(call)) {
            flags.insert("unmatched_calls");
        }
        if !self
            .outputs
            .iter()
            .all(|output| self.calls.contains_key(output))
        {
            flags.insert("unmatched_outputs");
        }
        flags
    }

    /// `input_dependencies` in encoded form.
    #[must_use]
    pub fn input_dependencies(&self) -> Value {
        let mut required: Vec<i64> = self.required.iter().copied().collect();
        required.sort_unstable();
        let edges: Vec<Value> = self
            .edges
            .iter()
            .map(|(dependent, call)| {
                openai_responses_proxy_rust_runtime::json_value::tuple_value(vec![
                    json!(dependent),
                    json!(call),
                ])
            })
            .collect();
        json!({
            "$object": "InputDependencies",
            "attrs": {
                "edges": edges,
                "required": {"$set": required},
            }
        })
    }
}
