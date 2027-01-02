//! Request, item, content, and projection replay for the Responses wire contract.

use openai_responses_proxy_rust_runtime::errors;
mod content;
pub mod input;
pub mod items;
pub mod projection;
pub mod values;

use serde_json::Value;

fn tuple(values: Vec<Value>) -> Value {
    openai_responses_proxy_rust_runtime::json_value::tuple_value(values)
}

/// An error rejecting a request with the given reason.
pub fn reject(reason: String) -> errors::Result<Value> {
    content::reject_exported(reason)
}

/// Whether a content value is a non-empty list of text blocks whose text is empty.
pub fn is_empty_text_content(value: Value) -> errors::Result<bool> {
    Ok(content::is_empty_text_content(&value))
}

/// Project input content; `root_ciphertext` is nonzero when the enclosing item carries
/// `encrypted_content`.
pub fn project_input_content(
    value: Value,
    allow_images: bool,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> errors::Result<Value> {
    let out =
        content::project_input_content(&value, allow_images, encrypted_marker, root_ciphertext)?;
    Ok(tuple(vec![
        out.projected,
        Value::Bool(out.changed),
        values::int_value(out.encrypted),
        values::int_value(out.markers),
        values::int_value(out.local_images),
    ]))
}

/// Project assistant text; `root_ciphertext` is nonzero when the enclosing item carries
/// `encrypted_content`.
pub fn project_assistant_text(
    value: Value,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> errors::Result<Value> {
    let out = content::project_assistant_text(&value, encrypted_marker, root_ciphertext)?;
    Ok(tuple(vec![
        values::str_to_value(&out.text),
        Value::Bool(out.changed),
        values::int_value(out.encrypted),
        values::int_value(out.markers),
    ]))
}

/// Whether an assistant item is an empty-text placeholder.
pub fn empty_assistant_placeholder(value: Value) -> errors::Result<bool> {
    Ok(content::empty_assistant_placeholder(&value))
}

/// Project input items; `degrade_encrypted_agents` degrades encrypted agent messages to a
/// portable assistant message.
pub fn project_input(items: Vec<Value>, degrade_encrypted_agents: bool) -> errors::Result<Value> {
    input::project_input(items, degrade_encrypted_agents)
}

/// Whether an item is a current-turn control item (tool catalog or compaction trigger).
pub fn is_current_turn_control(item: Value) -> errors::Result<bool> {
    Ok(items::is_current_turn_control(&item))
}

/// Whether an item must be retained for the current turn.
pub fn is_required_current_turn_item(item: Value) -> errors::Result<bool> {
    Ok(items::is_required_current_turn_item(&item))
}

/// The recognized item type names as an encoded `$set`.
pub fn item_types() -> errors::Result<Value> {
    Ok(items::item_types())
}

/// The call argument field name for each item type that has one.
pub fn call_argument_fields() -> errors::Result<Value> {
    Ok(items::call_argument_fields())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reject_uses_the_projection_error_class() {
        let err = reject("invalid_content".to_string()).unwrap_err();
        assert_eq!(err, "ProjectionRejectedError: invalid_content");
    }

    #[test]
    fn empty_text_content_accepts_only_empty_text_blocks() {
        assert!(is_empty_text_content(json!([{"type": "input_text", "text": ""}])).unwrap());
        assert!(!is_empty_text_content(json!([{"type": "input_text", "text": "x"}])).unwrap());
        assert!(!is_empty_text_content(json!([])).unwrap());
        assert!(!is_empty_text_content(json!("")).unwrap());
    }

    #[test]
    fn input_content_projects_text_and_counts_encrypted() {
        let out = project_input_content(
            json!([
                {"type": "input_text", "text": "hi", "prompt_cache_breakpoint": {"mode": "explicit"}},
                {"type": "encrypted_content", "data": "x"}
            ]),
            true,
            false,
            0,
        )
        .unwrap();
        assert_eq!(
            out,
            json!({"$tuple": [
                [{"type": "input_text", "text": "hi"}],
                true,
                1,
                0,
                0
            ]})
        );
    }

    #[test]
    fn assistant_text_marks_encrypted_text() {
        let out = project_assistant_text(json!("hello"), true, 1).unwrap();
        assert_eq!(
            out,
            json!({"$tuple": [
                "hello\n[opaque provider content omitted: not portable across providers]",
                true,
                1,
                1
            ]})
        );
    }

    #[test]
    fn item_types_is_a_sorted_frozenset() {
        let out = item_types().unwrap();
        let set = out["$set"].as_array().unwrap();
        assert_eq!(set.len(), 32);
        assert_eq!(set[0], "additional_tools");
        assert_eq!(set[31], "web_search_call");
    }

    #[test]
    fn call_argument_fields_keeps_policy_order() {
        let out = call_argument_fields().unwrap();
        assert_eq!(
            serde_json::to_string(&out).unwrap(),
            r#"{"function_call":"arguments","custom_tool_call":"input"}"#
        );
    }

    #[test]
    fn project_input_tracks_call_and_output_dependencies() {
        let items = vec![
            json!({"type": "message", "role": "user", "content": "hi"}),
            json!({"type": "function_call", "call_id": "c1", "name": "f", "arguments": "{}"}),
            json!({"type": "function_call_output", "call_id": "c1", "output": "ok"}),
        ];
        let out = project_input(items, false).unwrap();
        let deps = &out["$tuple"][2];
        assert_eq!(deps["$object"], "InputDependencies");
        assert_eq!(deps["attrs"]["edges"], json!([{"$tuple": [2, 1]}]));
        assert_eq!(deps["attrs"]["required"], json!({"$set": []}));
    }

    #[test]
    fn unknown_item_type_is_rejected() {
        let err = project_input(vec![json!({"type": "mystery"})], false).unwrap_err();
        assert!(err.to_string().ends_with(": unknown_item_type"), "{err}");
    }
}
