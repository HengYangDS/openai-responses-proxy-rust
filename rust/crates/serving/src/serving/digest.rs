//! Canonical aggregate identity for an explicit serving-file digest map, ported from `serving/digest.py`.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use openai_responses_proxy_rust_relay::protocol::protocol::pyencode::py_float_repr;
use openai_responses_proxy_rust_runtime::json_value::is_json_object;

pub const SHA256_HEX_LENGTH: usize = 64;
pub const PAYLOAD_DIGEST_ERROR: &str =
    "openai_responses_proxy_rust.serving.digest.PayloadDigestError";

pub fn payload_digest_error(message: &str) -> String {
    format!("{PAYLOAD_DIGEST_ERROR}: {message}")
}

pub fn is_sha256_text(text: &str) -> bool {
    text.len() == SHA256_HEX_LENGTH
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_sha256(value: &Value) -> bool {
    matches!(value, Value::String(text) if is_sha256_text(text))
}

/// A Python dict crosses as a plain object, except a marker-shaped dict, which pyconv wraps
/// under `$object`; unwrap that wrapper so the dict the original saw is read back.
pub fn object_view(value: &Value) -> Option<&Map<String, Value>> {
    let Value::Object(map) = value else {
        return None;
    };
    if map.len() == 1
        && let Some(Value::Object(inner)) = map.get("$object")
    {
        return Some(inner);
    }
    Some(map)
}

fn marker(o: &Map<String, Value>) -> Option<(&str, &Value)> {
    if o.len() == 1 {
        let (key, inner) = o.iter().next()?;
        if key.starts_with('$') {
            return Some((key.as_str(), inner));
        }
    }
    None
}

fn is_json_object_value(value: &Value) -> bool {
    if let Value::Object(map) = value {
        let instance = map.len() == 2
            && map.get("$object").is_some_and(|v| !v.is_object())
            && map.contains_key("attrs");
        let repr = map.len() == 2 && map.contains_key("$repr") && map.contains_key("text");
        if instance || repr {
            return false;
        }
    }
    is_json_object(value.clone()).ok() == Some(Value::Bool(true)) && object_view(value).is_some()
}

fn encode_json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn decode_marker_string(key: &str, inner: &Value) -> Option<String> {
    match key {
        "$utf16" => {
            let units: Vec<u16> = inner
                .as_array()?
                .iter()
                .filter_map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()))
                .collect();
            String::from_utf16(&units).ok()
        }
        "$codepoints" => {
            let mut out = String::new();
            for point in inner.as_array()? {
                let code = point.as_u64().and_then(|n| u32::try_from(n).ok())?;
                out.push(char::from_u32(code)?);
            }
            Some(out)
        }
        _ => None,
    }
}

fn encode_canonical_object(o: &Map<String, Value>, out: &mut String) -> Result<(), ()> {
    let mut keys: Vec<&String> = o.keys().collect();
    keys.sort();
    out.push('{');
    for (index, key) in keys.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        encode_json_string(key, out);
        out.push(':');
        encode_canonical(&o[*key], out)?;
    }
    out.push('}');
    Ok(())
}

fn encode_canonical(value: &Value, out: &mut String) -> Result<(), ()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if n.is_f64() {
                out.push_str(&py_float_repr(n.as_f64().ok_or(())?));
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else {
                out.push_str(&n.as_u64().ok_or(())?.to_string());
            }
        }
        Value::String(text) => encode_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_canonical(item, out)?;
            }
            out.push(']');
        }
        Value::Object(o) => {
            if let Some((key, inner)) = marker(o) {
                match key {
                    "$int" => {
                        out.push_str(inner.as_str().ok_or(())?);
                        return Ok(());
                    }
                    "$num" | "$float" => {
                        let text = inner.as_str().ok_or(())?;
                        if key == "$num" && text == "-0" {
                            out.push_str("-0.0");
                        } else {
                            let number = text.parse::<f64>().map_err(|_| ())?;
                            out.push_str(&py_float_repr(number));
                        }
                        return Ok(());
                    }
                    "$utf16" | "$codepoints" => {
                        let text = decode_marker_string(key, inner).ok_or(())?;
                        encode_json_string(&text, out);
                        return Ok(());
                    }
                    "$object" => {
                        let Value::Object(inner) = inner else {
                            return Err(());
                        };
                        return encode_canonical_object(inner, out);
                    }
                    _ => return Err(()),
                }
            }
            encode_canonical_object(o, out)?;
        }
    }
    Ok(())
}

/// Port of `canonical_json` (`serving/digest.py:25`).
pub fn canonical_json(value: Value) -> Result<Vec<u8>, String> {
    if !is_json_object_value(&value) {
        return Err(payload_digest_error(
            "canonical JSON requires a finite object with string keys",
        ));
    }
    let mut out = String::new();
    encode_canonical(&value, &mut out)
        .map_err(|()| payload_digest_error("canonical JSON is not valid UTF-8"))?;
    out.push('\n');
    Ok(out.into_bytes())
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) => {
            if n.is_f64() {
                "float"
            } else {
                "int"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn decode_hex(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index + 1 < bytes.len() {
        let pair = std::str::from_utf8(&bytes[index..index + 2]).unwrap_or("00");
        out.push(u8::from_str_radix(pair, 16).unwrap_or(0));
        index += 2;
    }
    out
}

pub fn aggregate_entries(entries: &[(String, String)]) -> Result<String, String> {
    let mut sorted: Vec<&(String, String)> = entries.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut aggregate = Sha256::new();
    for (relative, digest) in sorted {
        if relative.is_empty() || !is_sha256_text(digest) {
            return Err(payload_digest_error(&format!(
                "invalid serving payload digest: {relative}"
            )));
        }
        let path_bytes = relative.as_bytes();
        let digest_bytes = decode_hex(digest);
        aggregate.update((path_bytes.len() as u64).to_be_bytes());
        aggregate.update(path_bytes);
        aggregate.update((digest_bytes.len() as u64).to_be_bytes());
        aggregate.update(digest_bytes);
    }
    Ok(hex_lower(&aggregate.finalize()))
}

/// Port of `aggregate_file_digests_sha256` (`serving/digest.py:36`).
pub fn aggregate_file_digests_sha256(file_digests: Value) -> Result<String, String> {
    let Some(map) = object_view(&file_digests) else {
        return Err(format!(
            "TypeError: '{}' object is not iterable",
            type_name(&file_digests)
        ));
    };
    let mut entries = Vec::with_capacity(map.len());
    for (relative, digest) in map {
        let digest = match digest {
            Value::String(text) => text.clone(),
            other => {
                return Err(format!(
                    "TypeError: expected string or bytes-like object, got '{}'",
                    type_name(other)
                ));
            }
        };
        entries.push((relative.clone(), digest));
    }
    aggregate_entries(&entries)
}

pub fn os_error_json(errno: i32, class: &str, strerror: &str, filename: &str) -> String {
    let message = format!("[Errno {errno}] {strerror}: '{filename}'");
    json!({"$error": {
        "type": class,
        "message": message,
        "args": [errno, strerror],
        "filename": filename,
    }})
    .to_string()
}

fn strerror(errno: i32) -> &'static str {
    match errno {
        2 => "No such file or directory",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        36 => "File name too long",
        40 => "Too many levels of symbolic links",
        _ => "Unknown error",
    }
}

fn error_class(errno: i32) -> &'static str {
    match errno {
        2 => "FileNotFoundError",
        13 => "PermissionError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        _ => "OSError",
    }
}

pub fn normalize_py_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let absolute = text.starts_with('/');
    let parts: Vec<&str> = text
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if absolute {
        if parts.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", parts.join("/"))
        }
    } else if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

pub fn io_error_json(error: &std::io::Error, path: &Path) -> String {
    let filename = normalize_py_path(path);
    let errno = error.raw_os_error().unwrap_or(5);
    os_error_json(errno, error_class(errno), strerror(errno), &filename)
}

/// Port of `sha256_file` (`serving/digest.py:55`).
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let opened = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    let mut file = File::open(opened).map_err(|error| io_error_json(&error, path))?;
    let mut value = Sha256::new();
    let mut block = vec![0u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut block)
            .map_err(|error| io_error_json(&error, path))?;
        if read == 0 {
            break;
        }
        value.update(&block[..read]);
    }
    Ok(hex_lower(&value.finalize()))
}
