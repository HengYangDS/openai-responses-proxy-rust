//! Provider-portable message content projection.

use serde_json::{Map, Value, json};

use super::pyval::{
    DictRef, as_dict, as_list, is_nonempty_py_str, is_py_str, py_eq, py_str_equals, py_str_points,
    str_to_value,
};

mod url;

use url::is_replayable_image_url;

pub(super) const OPAQUE_CONTENT_MARKER: &str =
    "[opaque provider content omitted: not portable across providers]";
const REJECTED: &str = "openai_responses_proxy.protocol.replay.content.ProjectionRejectedError";

/// The error the source raises for every rejected structure.
pub(super) fn reject<T>(reason: &str) -> Result<T, String> {
    Err(format!("{REJECTED}: {reason}"))
}

fn reject_value(reason: &str) -> String {
    format!("{REJECTED}: {reason}")
}

fn is_str(value: Option<&Value>, text: &str) -> bool {
    value.is_some_and(|v| py_str_equals(v, text))
}

fn is_in(value: Option<&Value>, choices: &[&str]) -> bool {
    choices.iter().any(|c| is_str(value, c))
}

fn text_block_value(typed: &DictRef, block_type: Option<&Value>) -> Result<Vec<u32>, String> {
    if is_str(block_type, "input_text") {
        if !typed.keys_within(&["type", "text", "prompt_cache_breakpoint"]) {
            return reject("invalid_text_block");
        }
        if let Some(breakpoint) = typed.get("prompt_cache_breakpoint")
            && !breakpoint.is_null()
            && !py_eq(breakpoint, &json!({"mode": "explicit"}))
        {
            return reject("invalid_text_block");
        }
    } else {
        if !typed.keys_within(&["type", "text", "annotations", "logprobs"]) {
            return reject("invalid_text_block");
        }
        if let Some(annotations) = typed.get("annotations")
            && as_list(annotations).is_none()
        {
            return reject("invalid_text_block");
        }
        if let Some(logprobs) = typed.get("logprobs")
            && !logprobs.is_null()
            && as_list(logprobs).is_none()
        {
            return reject("invalid_text_block");
        }
    }
    let Some(text) = typed.get("text").and_then(py_str_points) else {
        return reject("invalid_text_block");
    };
    Ok(text)
}

/// Port of `is_empty_text_content` (`src/openai_responses_proxy/protocol/replay/content.py:77`).
pub fn is_empty_text_content(value: &Value) -> bool {
    let Some(items) = as_list(value) else {
        return false;
    };
    if items.is_empty() {
        return false;
    }
    for block in items {
        let Some(typed) = as_dict(block) else {
            return false;
        };
        let block_type = typed.get("type");
        if !is_in(block_type, &["input_text", "output_text"]) {
            return false;
        }
        match text_block_value(&typed, block_type) {
            Ok(text) if text.is_empty() => {}
            _ => return false,
        }
    }
    true
}

/// Port of `empty_assistant_placeholder` (`src/openai_responses_proxy/protocol/replay/content.py:228`).
pub fn empty_assistant_placeholder(value: &Value) -> bool {
    let Some(items) = as_list(value) else {
        return false;
    };
    if items.len() != 1 {
        return false;
    }
    let Some(typed) = as_dict(&items[0]) else {
        return false;
    };
    let block_type = typed.get("type");
    if !is_str(block_type, "output_text") {
        return false;
    }
    text_block_value(&typed, block_type).is_ok_and(|text| text.is_empty())
}

pub(super) struct InputContent {
    pub(super) projected: Value,
    pub(super) changed: bool,
    pub(super) encrypted: i128,
    pub(super) markers: i128,
    pub(super) local_images: i128,
}

/// Port of `project_input_content` (`src/openai_responses_proxy/protocol/replay/content.py:96`).
pub(super) fn project_input_content(
    value: &Value,
    allow_images: bool,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> Result<InputContent, String> {
    if let Some(points) = py_str_points(value)
        && !points.is_empty()
    {
        return Ok(InputContent {
            projected: str_to_value(&points),
            changed: root_ciphertext != 0,
            encrypted: i128::from(root_ciphertext),
            markers: 0,
            local_images: 0,
        });
    }
    if value.is_null() || is_py_str(value) {
        if root_ciphertext != 0 && encrypted_marker {
            return Ok(InputContent {
                projected: json!([{"type": "input_text", "text": OPAQUE_CONTENT_MARKER}]),
                changed: true,
                encrypted: i128::from(root_ciphertext),
                markers: 1,
                local_images: 0,
            });
        }
        return reject(if is_py_str(value) {
            "empty_text_content"
        } else {
            "invalid_content"
        });
    }
    let Some(blocks) = as_list(value) else {
        return reject("invalid_content");
    };
    let mut projected: Vec<Value> = Vec::new();
    let mut changed = root_ciphertext != 0;
    let mut encrypted = i128::from(root_ciphertext);
    let mut local_images = 0i128;
    for block in blocks {
        let Some(typed) = as_dict(block) else {
            return reject("invalid_content_block");
        };
        let block_type = typed.get("type");
        if is_in(block_type, &["input_text", "output_text"]) {
            let text = text_block_value(&typed, block_type)?;
            let mut item = Map::new();
            item.insert("type".into(), json!("input_text"));
            item.insert("text".into(), str_to_value(&text));
            projected.push(Value::Object(item));
            changed = changed
                || !typed.keys_equal(&["type", "text"])
                || !is_str(block_type, "input_text");
        } else if is_str(block_type, "refusal") {
            if !typed.keys_equal(&["type", "refusal"])
                || !typed.get("refusal").is_some_and(is_py_str)
            {
                return reject("invalid_refusal_block");
            }
            return reject("invalid_refusal_role");
        } else if is_str(block_type, "encrypted_content") {
            encrypted += 1;
            changed = true;
        } else if is_str(block_type, "input_image") && allow_images {
            if !typed.keys_within(&["type", "image_url", "detail"]) {
                return reject("invalid_image_block");
            }
            let image_url = typed.get("image_url");
            if !image_url.is_some_and(is_replayable_image_url) {
                local_images += 1;
                changed = true;
                continue;
            }
            let mut image = Map::new();
            image.insert("type".into(), json!("input_image"));
            image.insert(
                "image_url".into(),
                image_url.cloned().unwrap_or(Value::Null),
            );
            if let Some(detail) = typed.get("detail")
                && !detail.is_null()
            {
                if !is_in(Some(detail), &["low", "high", "auto", "original"]) {
                    return reject("invalid_image_detail");
                }
                image.insert("detail".into(), detail.clone());
            }
            projected.push(Value::Object(image));
        } else {
            return reject("unknown_content_type");
        }
    }
    let mut markers = 0i128;
    let only_empty_text = is_empty_text_content(&Value::Array(projected.clone()));
    if encrypted != 0 && encrypted_marker && (projected.is_empty() || only_empty_text) {
        projected.clear();
        projected.push(json!({"type": "input_text", "text": OPAQUE_CONTENT_MARKER}));
        markers = 1;
        changed = true;
    }
    if projected.is_empty() || (only_empty_text && markers == 0) {
        return reject("empty_portable_content");
    }
    Ok(InputContent {
        projected: Value::Array(projected),
        changed,
        encrypted,
        markers,
        local_images,
    })
}

pub(super) struct AssistantText {
    pub(super) text: Vec<u32>,
    pub(super) changed: bool,
    pub(super) encrypted: i128,
    pub(super) markers: i128,
}

/// Port of `project_assistant_text` (`src/openai_responses_proxy/protocol/replay/content.py:170`).
pub(super) fn project_assistant_text(
    value: &Value,
    encrypted_marker: bool,
    root_ciphertext: i64,
) -> Result<AssistantText, String> {
    if let Some(points) = py_str_points(value) {
        if !points.is_empty() {
            if root_ciphertext != 0 && encrypted_marker {
                let mut text = points;
                if text.last() != Some(&0x0a) {
                    text.push(0x0a);
                }
                text.extend(OPAQUE_CONTENT_MARKER.chars().map(u32::from));
                return Ok(AssistantText {
                    text,
                    changed: true,
                    encrypted: i128::from(root_ciphertext),
                    markers: 1,
                });
            }
            return Ok(AssistantText {
                text: points,
                changed: root_ciphertext != 0,
                encrypted: i128::from(root_ciphertext),
                markers: 0,
            });
        }
        if root_ciphertext != 0 && encrypted_marker {
            return Ok(AssistantText {
                text: OPAQUE_CONTENT_MARKER.chars().map(u32::from).collect(),
                changed: true,
                encrypted: i128::from(root_ciphertext),
                markers: 1,
            });
        }
        return reject("empty_text_content");
    }
    let Some(blocks) = as_list(value) else {
        if root_ciphertext != 0 && value.is_null() && encrypted_marker {
            return Ok(AssistantText {
                text: OPAQUE_CONTENT_MARKER.chars().map(u32::from).collect(),
                changed: true,
                encrypted: i128::from(root_ciphertext),
                markers: 1,
            });
        }
        return reject("invalid_content");
    };
    let mut text: Vec<u32> = Vec::new();
    let mut encrypted = i128::from(root_ciphertext);
    let mut changed = root_ciphertext != 0;
    for block in blocks {
        let Some(typed) = as_dict(block) else {
            return reject("invalid_content_block");
        };
        let block_type = typed.get("type");
        if is_in(block_type, &["input_text", "output_text"]) {
            text.extend(text_block_value(&typed, block_type)?);
            changed = true;
        } else if is_str(block_type, "refusal") {
            let refusal = typed.get("refusal").and_then(py_str_points);
            if !typed.keys_equal(&["type", "refusal"]) {
                return reject("invalid_refusal_block");
            }
            let Some(refusal) = refusal else {
                return reject("invalid_refusal_block");
            };
            text.extend(refusal);
            changed = true;
        } else if is_str(block_type, "encrypted_content") {
            encrypted += 1;
            changed = true;
        } else if is_str(block_type, "input_image") {
            return reject("unsupported_assistant_image");
        } else {
            return reject("unknown_content_type");
        }
    }
    let mut markers = 0i128;
    if encrypted != 0 && encrypted_marker {
        if !text.is_empty() && text.last() != Some(&0x0a) {
            text.push(0x0a);
        }
        text.extend(OPAQUE_CONTENT_MARKER.chars().map(u32::from));
        markers = 1;
    }
    if text.is_empty() {
        return reject("empty_portable_content");
    }
    Ok(AssistantText {
        text,
        changed,
        encrypted,
        markers,
    })
}

/// The exported `reject`: always the source's error.
pub(super) fn reject_exported(reason: String) -> Result<Value, String> {
    Err(reject_value(&reason))
}

/// `is_nonempty_py_str` for callers in this module.
pub(super) fn nonempty_str(value: Option<&Value>) -> bool {
    value.is_some_and(is_nonempty_py_str)
}
