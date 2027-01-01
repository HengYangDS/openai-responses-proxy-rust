//! One upstream exchange and its bounded recovery state machine.

use std::time::Duration;

use serde_json::Value;

use super::clock;
use super::exchange_state::Exchange;
use super::{encoded, operational_log, settings, upstream};
use openai_responses_proxy_rust_runtime::errors;

pub(super) const MAX_ATTEMPTS: i64 = 4;
const BACKOFFS: [f64; 3] = [0.4, 1.0, 2.0];
pub(super) const RESPONSE_FAILED_DIALOGUE_SLOTS: i64 = 1;
pub(super) const INPUT_VARIANT_DIALOGUE_SLOTS: i64 = 1;
pub(super) const PROVIDER_BOUND_DEGRADATION_SLOTS: i64 = 1;

pub(crate) fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn decode_bytes(value: &Value) -> errors::Result<Vec<u8>> {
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

pub(super) fn dict_int(map: &Value, key: &str) -> errors::Result<i64> {
    let found = encoded::dict_get_opt(map, key)?;
    match found.and_then(|v| encoded::as_int(&v)) {
        Some(value) => Ok(value as i64),
        None => Err(errors::labelled(errors::MISSING_KEY, &format!("'{key}'"))),
    }
}

pub(super) fn dict_bool(map: &Value, key: &str, default: bool) -> errors::Result<bool> {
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

/// Open one upstream attempt within the exchange deadline.
pub(crate) fn exchange_upstream(
    exchange: &Exchange,
    body: Option<&[u8]>,
    deadline: Option<f64>,
) -> errors::Result<upstream::ResponseLease> {
    let own_deadline = exchange.deadline;
    let deadline = match deadline {
        None => own_deadline,
        Some(given) if given < own_deadline => given,
        Some(_) => own_deadline,
    };
    let timeout = settings::upstream_timeout()
        .get()
        .min(deadline - clock::monotonic());
    if timeout <= 0.0 {
        return Err(upstream::exchange_deadline(
            "upstream deadline expired before header acquisition",
        ));
    }
    let payload = match body {
        Some(bytes) => bytes.to_vec(),
        None => exchange.attempt_body.clone(),
    };
    let opened = validate_request(&exchange.url, &exchange.headers).and_then(|()| {
        upstream::open_request(
            &exchange.url,
            &exchange.method,
            &exchange.headers,
            &payload,
            timeout,
        )
    });
    match opened {
        Ok(response) => {
            let response = upstream::ResponseLease::new(response);
            if clock::monotonic() >= deadline {
                return Err(upstream::exchange_deadline(
                    "upstream header deadline expired",
                ));
            }
            Ok(response)
        }
        Err(error) => {
            if clock::monotonic() >= deadline {
                if is_http_error(&error) {
                    drop(upstream::http_error_response(&error));
                }
                return Err(upstream::exchange_deadline(
                    "upstream header deadline expired",
                ));
            }
            Err(error)
        }
    }
}

/// Validate the request target and header names in construction order.
fn validate_request(url: &str, headers: &Value) -> errors::Result<()> {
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

pub(crate) fn request_scheme_text(base: &str, full: &str) -> errors::Result<String> {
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

/// Extract the host from a URL, rejecting malformed bracketed IPv6 hosts.
fn unparse_host(url: &str) -> errors::Result<Option<String>> {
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
pub(crate) fn repr_text(text: &str) -> String {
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

/// Wait for recovery only when a retry still fits.
pub(crate) fn exchange_pause(exchange: &Exchange, delay: f64) -> errors::Result<()> {
    let deadline = exchange.deadline;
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

/// Log one exchange event with its request path and upstream origin.
pub(crate) fn exchange_log(exchange: &Exchange, event: &str, detail: &str) -> errors::Result<()> {
    let path_value = encoded::get_attr(&exchange.handler, "path")?;
    let path = match encoded::str_text(&path_value) {
        Some(text) => operational_log::safe_request_path(&text),
        None => "/invalid-path".to_string(),
    };
    operational_log::log(&format!(
        "req={} event={event} upstream={} {detail}path={path}",
        exchange.request_id, exchange.origin
    ));
    Ok(())
}

pub(crate) use super::exchange_recovery::{
    apply_provider_bound_degradation, input_variant_accepted, input_variant_exhausted,
    prepare_provider_bound_degradation, provider_bound_accepted,
};
use super::exchange_retry::is_http_error;
pub(crate) use super::exchange_retry::{is_exchange_deadline, open_upstream};

/// `open_readonly`: acquire success or HTTP-error headers once within the catalog deadline.
pub(crate) fn open_readonly(
    url: &str,
    method: &str,
    headers: &Value,
    deadline: f64,
) -> errors::Result<upstream::ResponseLease> {
    let timeout = deadline - clock::monotonic();
    if timeout <= 0.0 {
        return Err(upstream::exchange_deadline(
            "catalog deadline expired before headers",
        ));
    }
    let opened = validate_request(url, headers)
        .and_then(|()| upstream::open_request(url, method, headers, &[], timeout));
    let response = match opened {
        Ok(response) => upstream::ResponseLease::new(response),
        Err(error) if is_http_error(&error) => upstream::http_error_response(&error)
            .unwrap_or_else(|| upstream::ResponseLease::new(Value::String(error.to_string()))),
        Err(error) => return Err(error),
    };
    if clock::monotonic() >= deadline {
        return Err(upstream::exchange_deadline(
            "catalog header deadline expired",
        ));
    }
    Ok(response)
}
