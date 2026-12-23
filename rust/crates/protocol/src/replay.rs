//! The Rust port of `src/openai_responses_proxy/protocol/replay/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

mod content;
pub mod input;
pub mod items;
pub mod projection;
pub mod pyval;

use serde_json::{Value, json};

fn tuple(values: Vec<Value>) -> Value {
    json!({"$tuple": values})
}

/// Port of `reject` (`src/openai_responses_proxy/protocol/replay/content.py:20`).
pub fn reject(reason: String) -> Result<serde_json::Value, String> {
    content::reject_exported(reason)
}

/// Port of `is_empty_text_content` (`src/openai_responses_proxy/protocol/replay/content.py:77`).
pub fn is_empty_text_content(value: serde_json::Value) -> Result<bool, String> {
    Ok(content::is_empty_text_content(&value))
}

/// Port of `project_input_content` (`src/openai_responses_proxy/protocol/replay/content.py:96`).
///
/// `root_ciphertext` defaults to `0` in the source.
pub fn project_input_content(
    value: serde_json::Value,
    allow_images: bool,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> Result<serde_json::Value, String> {
    let out =
        content::project_input_content(&value, allow_images, encrypted_marker, root_ciphertext)?;
    Ok(tuple(vec![
        out.projected,
        Value::Bool(out.changed),
        pyval::py_int(out.encrypted),
        pyval::py_int(out.markers),
        pyval::py_int(out.local_images),
    ]))
}

/// Port of `project_assistant_text` (`src/openai_responses_proxy/protocol/replay/content.py:170`).
///
/// `root_ciphertext` defaults to `0` in the source.
pub fn project_assistant_text(
    value: serde_json::Value,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> Result<serde_json::Value, String> {
    let out = content::project_assistant_text(&value, encrypted_marker, root_ciphertext)?;
    Ok(tuple(vec![
        pyval::str_to_value(&out.text),
        Value::Bool(out.changed),
        pyval::py_int(out.encrypted),
        pyval::py_int(out.markers),
    ]))
}

/// Port of `empty_assistant_placeholder` (`src/openai_responses_proxy/protocol/replay/content.py:228`).
pub fn empty_assistant_placeholder(value: serde_json::Value) -> Result<bool, String> {
    Ok(content::empty_assistant_placeholder(&value))
}

/// Port of `project_input` (`src/openai_responses_proxy/protocol/replay/input.py:473`).
///
/// `degrade_encrypted_agents` defaults to `False` in the source.
pub fn project_input(
    items: Vec<serde_json::Value>,
    degrade_encrypted_agents: bool,
) -> Result<serde_json::Value, String> {
    input::project_input(items, degrade_encrypted_agents)
}

/// Port of `is_current_turn_control` (`src/openai_responses_proxy/protocol/replay/items.py:137`).
pub fn is_current_turn_control(item: serde_json::Value) -> Result<bool, String> {
    Ok(items::is_current_turn_control(&item))
}

/// Port of `is_required_current_turn_item` (`src/openai_responses_proxy/protocol/replay/items.py:148`).
pub fn is_required_current_turn_item(item: serde_json::Value) -> Result<bool, String> {
    Ok(items::is_required_current_turn_item(&item))
}

/// Port of `item_types` (`src/openai_responses_proxy/protocol/replay/items.py:189`).
pub fn item_types() -> Result<serde_json::Value, String> {
    Ok(items::item_types())
}

/// Port of `call_argument_fields` (`src/openai_responses_proxy/protocol/replay/items.py:370`).
pub fn call_argument_fields() -> Result<serde_json::Value, String> {
    Ok(items::call_argument_fields())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_uses_the_source_error_class() {
        let err = reject("invalid_content".to_string()).unwrap_err();
        assert_eq!(
            err,
            "openai_responses_proxy_rust.protocol.replay.content.ProjectionRejectedError: invalid_content"
        );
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
        assert!(err.ends_with(": unknown_item_type"), "{err}");
    }
}
