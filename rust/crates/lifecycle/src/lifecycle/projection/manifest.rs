//! Installed payload manifest verification.

use std::path::Path;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::json_value::tuple_value;
use openai_responses_proxy_rust_serving::serving::digest;
use openai_responses_proxy_rust_serving::serving::inventory;

use super::super::context::RuntimeContext;
use super::{ProjectionError, encoded, owned_files, payload_manifest_path, serving_payload_sha256};

/// Verify the installed payload manifest and files, returning a `$tuple` of `(ok, detail)`.
pub fn verify_payload_manifest(ctx: &RuntimeContext) -> errors::Result<Value> {
    let manifest_path = payload_manifest_path(ctx);
    let content = match std::fs::read_to_string(encoded::fs_path(&manifest_path)) {
        Ok(value) => value,
        Err(_) => {
            return Ok(tuple_value(vec![
                json!(false),
                json!("installed payload manifest is unavailable"),
            ]));
        }
    };
    let manifest: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(_) => {
            return Ok(tuple_value(vec![
                json!(false),
                json!("installed payload manifest is unavailable"),
            ]));
        }
    };
    let Some(map) = encoded::dict_view(&manifest) else {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest schema is unsupported"),
        ]));
    };
    let schema = map.get("schema_version").cloned().unwrap_or(Value::Null);
    if !encoded::value_eq(&schema, &json!(inventory::MANIFEST_SCHEMA_VERSION)) {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest schema is unsupported"),
        ]));
    }
    let release = map.get("release").cloned().unwrap_or(Value::Null);
    let files = map.get("files").cloned().unwrap_or(Value::Null);
    let serving_files = map.get("serving_files").cloned().unwrap_or(Value::Null);
    let aggregate = map
        .get("serving_payload_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    let receipt_digest = map
        .get("release_receipt_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    let files_map = encoded::dict_view(&files);
    let serving_map = encoded::dict_view(&serving_files);
    if !matches!(release, Value::String(ref text) if !text.is_empty())
        || files_map.is_none_or(Map::is_empty)
        || serving_map.is_none_or(Map::is_empty)
        || !matches!(aggregate, Value::String(_))
        || !matches!(receipt_digest, Value::String(_))
    {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest is incomplete"),
        ]));
    }
    let Some(files_map) = files_map else {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest is incomplete"),
        ]));
    };
    let Some(serving_map) = serving_map else {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest is incomplete"),
        ]));
    };
    let declared = match owned_files::declared_files(&manifest) {
        Ok(value) => value,
        Err(error) => {
            let message = error
                .message_of(errors::INSTALL)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Ok(tuple_value(vec![json!(false), json!(message)]));
        }
    };
    let mut expected_files: Vec<String> = declared
        .get("$set")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    expected_files.sort();
    let required = inventory::executable();
    if !expected_files.iter().any(|name| name == &required)
        || expected_files
            .iter()
            .any(|name| !inventory::is_runtime_file(name))
    {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest file set mismatch"),
        ]));
    }
    let mut serving_names: Vec<String> = serving_map.keys().cloned().collect();
    serving_names.sort();
    if serving_names != expected_files {
        return Ok(tuple_value(vec![
            json!(false),
            json!("manifest serving file set mismatch"),
        ]));
    }
    for (relative, expected) in files_map {
        let digest_text = match expected {
            Value::String(text) if text.len() == digest::SHA256_HEX_LENGTH => text,
            _ => {
                return Ok(tuple_value(vec![
                    json!(false),
                    json!(format!("invalid digest: {relative}")),
                ]));
            }
        };
        let path = owned_files::path(Path::new(&ctx.payload_dir()), relative);
        let actual = match digest::sha256_file(&path) {
            Ok(value) => value,
            Err(_) => {
                return Ok(tuple_value(vec![
                    json!(false),
                    json!(format!("installed payload file is unavailable: {relative}")),
                ]));
            }
        };
        if &actual != digest_text {
            return Ok(tuple_value(vec![
                json!(false),
                json!(format!("hash mismatch: {relative}")),
            ]));
        }
    }
    for (relative, expected) in serving_map {
        let actual = files_map.get(relative).cloned().unwrap_or(Value::Null);
        if !encoded::value_eq(&actual, expected) {
            return Ok(tuple_value(vec![
                json!(false),
                json!(format!("serving digest mismatch: {relative}")),
            ]));
        }
    }
    let actual_aggregate = match serving_payload_sha256(&serving_files) {
        Ok(value) => value,
        Err(ProjectionError::Install(message)) => {
            return Ok(tuple_value(vec![json!(false), json!(message)]));
        }
        Err(ProjectionError::Other(message)) => {
            return Ok(tuple_value(vec![json!(false), json!(message.to_string())]));
        }
    };
    if !encoded::value_eq(&aggregate, &Value::String(actual_aggregate)) {
        return Ok(tuple_value(vec![
            json!(false),
            json!("serving payload aggregate mismatch"),
        ]));
    }
    let receipt_text = match &receipt_digest {
        Value::String(text) if text.len() == digest::SHA256_HEX_LENGTH => text.clone(),
        _ => {
            return Ok(tuple_value(vec![
                json!(false),
                json!("release receipt digest is invalid"),
            ]));
        }
    };
    let receipt_path = Path::new(&ctx.payload_dir()).join(inventory::RELEASE_RECEIPT_FILENAME);
    let actual_receipt = match digest::sha256_file(&receipt_path) {
        Ok(value) => value,
        Err(_) => {
            return Ok(tuple_value(vec![
                json!(false),
                json!("installed release receipt is unavailable"),
            ]));
        }
    };
    if actual_receipt != receipt_text {
        return Ok(tuple_value(vec![
            json!(false),
            json!("release receipt digest mismatch"),
        ]));
    }
    let release_text = release.as_str().unwrap_or("");
    Ok(tuple_value(vec![
        json!(true),
        json!(format!(
            "release {release_text}; {} files verified",
            files_map.len()
        )),
    ]))
}
