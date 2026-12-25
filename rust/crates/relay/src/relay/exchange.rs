//! One upstream exchange and its bounded recovery state machine.

use std::time::Duration;

use serde_json::{Value, json};

use super::clock;
use super::{encoded, operational_log, settings, upstream};
use crate::runtime::errors;

pub(super) const MAX_ATTEMPTS: i64 = 4;
const BACKOFFS: [f64; 3] = [0.4, 1.0, 2.0];
pub(super) const RESPONSE_FAILED_DIALOGUE_SLOTS: i64 = 1;
pub(super) const INPUT_VARIANT_DIALOGUE_SLOTS: i64 = 1;
pub(super) const PROVIDER_BOUND_DEGRADATION_SLOTS: i64 = 1;

pub fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

pub(super) fn attr(exchange: &Value, name: &str) -> Result<Value, String> {
    encoded::get_attr(exchange, name)
}

pub(super) fn set(exchange: &mut Value, name: &str, value: Value) -> Result<(), String> {
    encoded::set_attr(exchange, name, value)
}

fn attr_text(exchange: &Value, name: &str) -> Result<String, String> {
    let value = attr(exchange, name)?;
    encoded::str_text(&value).ok_or_else(|| encoded::attr_error(&value, "encode"))
}

pub(super) fn attr_f64(exchange: &Value, name: &str) -> Result<f64, String> {
    let value = attr(exchange, name)?;
    encoded::as_float(&value).ok_or_else(|| {
        errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "value of type '{}' is not a number",
                encoded::type_name(&value)
            ),
        )
    })
}

pub(super) fn attr_truthy(exchange: &Value, name: &str) -> Result<bool, String> {
    Ok(encoded::truthy(&attr(exchange, name)?))
}

pub(super) fn decode_bytes(value: &Value) -> Result<Vec<u8>, String> {
    if let Value::Object(map) = value
        && map.len() == 1
        && let Some(Value::Array(items)) = map.get("$bytes")
    {
        return Ok(items
            .iter()
            .filter_map(Value::as_u64)
            .map(|b| b as u8)
            .collect());
    }
    Err(errors::labelled(
        errors::INVALID_TYPE,
        &format!(
            "expected bytes, got a value of type '{}'",
            encoded::type_name(value)
        ),
    ))
}

pub(super) fn bytes_value(bytes: &[u8]) -> Value {
    json!({"$bytes": bytes})
}

pub(super) fn attr_bytes(exchange: &Value, name: &str) -> Result<Vec<u8>, String> {
    decode_bytes(&attr(exchange, name)?)
}

pub(super) fn tuple_pair(value: &Value) -> (Option<Vec<u8>>, Option<Value>) {
    let parts = value.get("$tuple").and_then(Value::as_array);
    let Some(parts) = parts else {
        return (None, None);
    };
    let body = parts
        .first()
        .filter(|v| !v.is_null())
        .and_then(|v| decode_bytes(v).ok());
    let metrics = parts
        .get(1)
        .filter(|v| !v.is_null() && v.is_object())
        .cloned();
    (body, metrics)
}

pub(super) fn dict_int(map: &Value, key: &str) -> Result<i64, String> {
    let found = encoded::dict_get_opt(map, key)?;
    match found.and_then(|v| encoded::as_int(&v)) {
        Some(value) => Ok(value as i64),
        None => Err(errors::labelled(errors::MISSING_KEY, &format!("'{key}'"))),
    }
}

pub(super) fn dict_bool(map: &Value, key: &str, default: bool) -> Result<bool, String> {
    match encoded::dict_get_opt(map, key)? {
        Some(value) => Ok(encoded::truthy(&value)),
        None => Ok(default),
    }
}

pub(super) fn backoff(index: i64) -> f64 {
    let len = BACKOFFS.len() as i64;
    let mut index = index;
    if index < 0 {
        index += len;
    }
    BACKOFFS[index.clamp(0, len - 1) as usize]
}

pub fn get_attr(exchange: &Value, name: &str) -> Result<Value, String> {
    attr(exchange, name)
}

pub(super) use super::downstream::error_label;

/// `Exchange.upstream()`: open one attempt within the exchange deadline.
pub fn exchange_upstream(
    exchange: &Value,
    body: Option<&[u8]>,
    deadline: Option<f64>,
) -> Result<Value, String> {
    let own_deadline = attr_f64(exchange, "deadline")?;
    let deadline = match deadline {
        None => own_deadline,
        Some(given) if given < own_deadline => given,
        Some(_) => own_deadline,
    };
    let timeout = settings::upstream_timeout().min(deadline - clock::monotonic());
    if timeout <= 0.0 {
        return Err(upstream::exchange_deadline(
            "upstream deadline expired before header acquisition",
        ));
    }
    let url = attr_text(exchange, "url")?;
    let method = attr_text(exchange, "method")?;
    let headers = attr(exchange, "headers")?;
    let payload = match body {
        Some(bytes) => bytes.to_vec(),
        None => attr_bytes(exchange, "attempt_body")?,
    };
    let opened = validate_request(&url, &headers)
        .and_then(|()| upstream::open_request(&url, &method, &headers, &payload, timeout));
    match opened {
        Ok(response) => {
            if clock::monotonic() >= deadline {
                upstream::close_quietly(&response);
                return Err(upstream::exchange_deadline(
                    "upstream header deadline expired",
                ));
            }
            Ok(response)
        }
        Err(error) => {
            if clock::monotonic() >= deadline {
                return Err(upstream::exchange_deadline(
                    "upstream header deadline expired",
                ));
            }
            Err(error)
        }
    }
}

/// Request construction order of `urllib.request.Request(url, data, method, headers)`.
fn validate_request(url: &str, headers: &Value) -> Result<(), String> {
    let base = url.split('#').next().unwrap_or(url);
    let _scheme = request_scheme_text(base, url)?;
    let _items = encoded::dict_items(headers)?;
    for (key, _value) in _items {
        if !encoded::is_str(&key) {
            return Err(encoded::attr_error(&key, "capitalize"));
        }
    }
    let _ = unparse_host(base)?;
    Ok(())
}

pub fn request_scheme_text(base: &str, full: &str) -> Result<String, String> {
    match base.find(':') {
        Some(colon) if colon > 0 && !base[..colon].contains('/') => {
            Ok(base[..colon].to_lowercase())
        }
        _ => Err(errors::labelled(
            errors::INVALID_VALUE,
            &format!("unsupported URL scheme: {}", repr_text(full)),
        )),
    }
}

/// `urllib.parse.urlparse(url)` host extraction with its IPv6 bracket validation.
fn unparse_host(url: &str) -> Result<Option<String>, String> {
    let base = url.split('#').next().unwrap_or(url);
    let Some(colon) = base.find(':') else {
        return Ok(None);
    };
    if colon == 0 || base[..colon].contains('/') {
        return Ok(None);
    }
    let rest = &base[colon + 1..];
    let Some(after) = rest.strip_prefix("//") else {
        return Ok(None);
    };
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let netloc = &after[..end];
    if let Some(open) = netloc.find('[') {
        let Some(close_rel) = netloc[open + 1..].find(']') else {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                "invalid IPv6 host in URL",
            ));
        };
        let close = open + 1 + close_rel;
        if netloc[close + 1..].contains('[') {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                "invalid IPv6 host in URL",
            ));
        }
    }
    let hostinfo = netloc.rsplit_once('@').map_or(netloc, |(_, tail)| tail);
    let host = hostinfo.split(':').next().unwrap_or("");
    Ok((!host.is_empty()).then(|| host.to_string()))
}

/// Single-quoted string representation for the common quoting cases.
pub fn repr_text(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// `Exchange.pause(delay)`: wait for recovery only when a retry still fits.
pub fn exchange_pause(exchange: &Value, delay: f64) -> Result<(), String> {
    let deadline = attr_f64(exchange, "deadline")?;
    if clock::monotonic() + delay >= deadline {
        return Err(upstream::exchange_deadline(
            "upstream deadline cannot admit the retry delay",
        ));
    }
    if delay < 0.0 {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "sleep length must be non-negative",
        ));
    }
    std::thread::sleep(Duration::from_secs_f64(delay));
    if clock::monotonic() >= deadline {
        return Err(upstream::exchange_deadline(
            "upstream deadline expired during retry delay",
        ));
    }
    Ok(())
}

/// `Exchange.log(event, detail)`.
pub fn exchange_log(exchange: &Value, event: &str, detail: &str) -> Result<(), String> {
    let handler = attr(exchange, "handler")?;
    let path_value = encoded::get_attr(&handler, "path")?;
    let path = match encoded::str_text(&path_value) {
        Some(text) => operational_log::safe_request_path(&text),
        None => "/invalid-path".to_string(),
    };
    let target = attr(exchange, "target")?;
    let origin_value = encoded::get_attr(&target, "origin")?;
    let origin = encoded::str_text(&origin_value).unwrap_or_default();
    let request_id = match encoded::as_int(&attr(exchange, "request_id")?) {
        Some(id) => id.to_string(),
        None => "0".to_string(),
    };
    operational_log::log(&format!(
        "req={request_id} event={event} upstream={origin} {detail}path={path}"
    ));
    Ok(())
}

pub use super::exchange_recovery::{
    apply_provider_bound_degradation, input_variant_accepted, input_variant_exhausted,
    prepare_provider_bound_degradation, provider_bound_accepted,
};
use super::exchange_retry::is_http_error;
pub use super::exchange_retry::{is_exchange_deadline, open_upstream};

/// `open_readonly`: acquire success or HTTP-error headers once within the catalog deadline.
pub fn open_readonly(
    url: &str,
    method: &str,
    headers: &Value,
    deadline: f64,
) -> Result<Value, String> {
    let timeout = deadline - clock::monotonic();
    if timeout <= 0.0 {
        return Err(upstream::exchange_deadline(
            "catalog deadline expired before headers",
        ));
    }
    let opened = validate_request(url, headers)
        .and_then(|()| upstream::open_request(url, method, headers, &[], timeout));
    let response = match opened {
        Ok(response) => response,
        Err(error) if is_http_error(&error) => {
            upstream::http_error_response(&error).unwrap_or(Value::String(error))
        }
        Err(error) => return Err(error),
    };
    if clock::monotonic() >= deadline {
        upstream::close_quietly(&response);
        return Err(upstream::exchange_deadline(
            "catalog header deadline expired",
        ));
    }
    Ok(response)
}
