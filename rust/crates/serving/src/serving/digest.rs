//! Canonical aggregate identity for an explicit serving-file digest map.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use openai_responses_proxy_rust_protocol::protocol::encode::float_repr;
use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_runtime::json_value::{is_json_object, type_name};

/// Length of a lowercase SHA-256 hex digest.
pub const SHA256_HEX_LENGTH: usize = 64;
/// A `PayloadDigestError` carrying `message`.
#[must_use]
pub fn payload_digest_error(message: &str) -> errors::ProductError {
    errors::labelled(errors::PAYLOAD_DIGEST, message)
}

/// Whether `text` is exactly 64 lowercase hex digits.
#[must_use]
pub fn is_sha256_text(text: &str) -> bool {
    text.len() == SHA256_HEX_LENGTH
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a JSON string is a lowercase SHA-256 hex digest.
#[must_use]
pub fn is_sha256(value: &Value) -> bool {
    matches!(value, Value::String(text) if is_sha256_text(text))
}

/// A dict crosses as a plain object, except a marker-shaped dict, which the value encoding
/// wraps under `$object`; unwrap that wrapper so the underlying dict is read back.
#[must_use]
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

fn encode_canonical_object(o: &Map<String, Value>, out: &mut String) -> Option<()> {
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
    Some(())
}

fn encode_canonical(value: &Value, out: &mut String) -> Option<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if n.is_f64() {
                out.push_str(&float_repr(n.as_f64()?));
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else {
                out.push_str(&n.as_u64()?.to_string());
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
                        out.push_str(inner.as_str()?);
                        return Some(());
                    }
                    "$num" | "$float" => {
                        let text = inner.as_str()?;
                        if key == "$num" && text == "-0" {
                            out.push_str("-0.0");
                        } else {
                            let number = text.parse::<f64>().ok()?;
                            out.push_str(&float_repr(number));
                        }
                        return Some(());
                    }
                    "$utf16" | "$codepoints" => {
                        let text = decode_marker_string(key, inner)?;
                        encode_json_string(&text, out);
                        return Some(());
                    }
                    "$object" => {
                        let Value::Object(inner) = inner else {
                            return None;
                        };
                        return encode_canonical_object(inner, out);
                    }
                    _ => return None,
                }
            }
            encode_canonical_object(o, out)?;
        }
    }
    Some(())
}

/// Encode a finite JSON object as canonical JSON with a trailing newline.
pub fn canonical_json(value: Value) -> errors::Result<Vec<u8>> {
    if !is_json_object_value(&value) {
        return Err(payload_digest_error(
            "canonical JSON requires a finite object with string keys",
        ));
    }
    let mut out = String::new();
    encode_canonical(&value, &mut out)
        .ok_or_else(|| payload_digest_error("canonical JSON is not valid UTF-8"))?;
    out.push('\n');
    Ok(out.into_bytes())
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

/// Aggregate relative-path and digest entries into one SHA-256 digest over sorted paths.
pub fn aggregate_entries(entries: &[(String, String)]) -> errors::Result<String> {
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

/// Aggregate a JSON map of relative paths to digests into one SHA-256 digest.
pub fn aggregate_file_digests_sha256(file_digests: Value) -> errors::Result<String> {
    let Some(map) = object_view(&file_digests) else {
        return Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "value of type '{}' is not iterable",
                type_name(&file_digests)
            ),
        ));
    };
    let mut entries = Vec::with_capacity(map.len());
    for (relative, digest) in map {
        let digest = match digest {
            Value::String(text) => text.clone(),
            other => {
                return Err(errors::labelled(
                    errors::INVALID_TYPE,
                    &format!(
                        "expected a string or bytes, got a value of type '{}'",
                        type_name(other)
                    ),
                ));
            }
        };
        entries.push((relative.clone(), digest));
    }
    aggregate_entries(&entries)
}

/// Build an encoded OS error from an errno, class, strerror text and filename.
#[must_use]
pub fn os_error_json(
    errno: i32,
    class: errors::ErrorClass,
    strerror: &str,
    filename: &str,
) -> errors::ProductError {
    let message = format!("[Errno {errno}] {strerror}: '{filename}'");
    errors::ProductError::encoded_with_filename(
        class,
        message,
        Some(json!([errno, strerror])),
        Some(filename.to_string()),
    )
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

/// Normalize a path lexically by collapsing empty and `.` segments.
#[must_use]
pub fn normalize_path(path: &Path) -> String {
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

/// Build an encoded OS error from a `std::io::Error` and its path.
#[must_use]
pub fn io_error_json(error: &std::io::Error, path: &Path) -> errors::ProductError {
    let filename = normalize_path(path);
    let errno = error.raw_os_error().unwrap_or(5);
    os_error_json(errno, errors::IO, strerror(errno), &filename)
}

/// The lowercase SHA-256 digest of a file contents.
pub fn sha256_file(path: &Path) -> errors::Result<String> {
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
