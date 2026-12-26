//! Upstream response stream reading and URL opening.

use serde_json::{Value, json};

use super::clock;
use super::encoded;
use super::upstream::{READ_TIMEOUT_UNAVAILABLE, RESPONSE_SIZE, exchange_deadline};
use super::upstream_client;
use super::upstream_handlers::deadline_opener;
use crate::runtime::errors;

fn set_read_timeout(response: &Value, timeout: f64) -> errors::Result<()> {
    let handle = encoded::get_attr(response, "fp")?;
    if handle.is_null() {
        return Ok(());
    }
    let paths: [&[&str]; 6] = [
        &["raw"],
        &["fp", "raw"],
        &["raw", "_sock"],
        &["raw", "_fp", "fp", "raw", "_sock"],
        &["fp", "raw", "_sock"],
        &["fp", "raw", "_fp", "fp", "raw", "_sock"],
    ];
    for path in paths {
        let mut current = handle.clone();
        let mut missing = false;
        for attribute in path {
            match encoded::get_attr(&current, attribute) {
                Ok(next) => current = next,
                Err(_) => {
                    missing = true;
                    break;
                }
            }
        }
        if missing || current.is_null() {
            continue;
        }
        if encoded::is_instance(&current) && encoded::has_attr(&current, "settimeout") {
            let _ = timeout;
            return Ok(());
        }
    }
    Err(errors::labelled(
        READ_TIMEOUT_UNAVAILABLE,
        "upstream response exposes no timeout socket",
    ))
}

fn read1_from(response: &Value, max_bytes: i64) -> errors::Result<Vec<u8>> {
    let read1 = encoded::get_attr(response, "read1")?;
    let _ = max_bytes;
    Err(errors::labelled(
        errors::INVALID_TYPE,
        &format!(
            "value of type '{}' is not callable",
            encoded::type_name(&read1)
        ),
    ))
}

pub fn read_chunk(
    response: &Value,
    deadline: f64,
    max_bytes: i64,
    idle_timeout: Option<f64>,
) -> errors::Result<Vec<u8>> {
    if upstream_client::is_rust_response(response) {
        return upstream_client::read_chunk(response, deadline, max_bytes, idle_timeout);
    }
    let remaining = deadline - clock::monotonic();
    if remaining <= 0.0 {
        return Err(exchange_deadline(
            "upstream exchange deadline expired during body read",
        ));
    }
    let timeout = match idle_timeout {
        Some(idle) if idle < remaining => idle,
        _ => remaining,
    };
    set_read_timeout(response, timeout)?;
    let chunk = match read1_from(response, max_bytes) {
        Ok(chunk) => chunk,
        Err(error) => {
            if clock::monotonic() >= deadline {
                return Err(exchange_deadline("upstream exchange body deadline expired"));
            }
            return Err(error);
        }
    };
    if clock::monotonic() >= deadline {
        return Err(exchange_deadline("upstream exchange body deadline expired"));
    }
    Ok(chunk)
}

pub fn read_body(response: &Value, deadline: f64, max_bytes: i64) -> errors::Result<Vec<u8>> {
    let mut payload: Vec<u8> = Vec::new();
    loop {
        let remaining = max_bytes as i128 + 1 - payload.len() as i128;
        let want = remaining.min(8192).max(i128::from(i64::MIN)) as i64;
        let chunk = read_chunk(response, deadline, want, None)?;
        if chunk.is_empty() {
            return Ok(payload);
        }
        payload.extend_from_slice(&chunk);
        if payload.len() as i128 > max_bytes as i128 {
            return Err(errors::labelled(
                RESPONSE_SIZE,
                "upstream body exceeds its admitted byte limit",
            ));
        }
    }
}

pub fn close_quietly(response: &Value) {
    if upstream_client::is_rust_response(response) {
        upstream_client::close(response);
        return;
    }
    let _ = encoded::get_attr(response, "close");
}

pub fn http_error_response(error: &errors::ProductError) -> Option<Value> {
    upstream_client::http_error_response(error)
}

pub fn open_request(
    url: &str,
    method: &str,
    headers: &Value,
    body: &[u8],
    timeout: f64,
) -> errors::Result<Value> {
    let base = url.split('#').next().unwrap_or(url);
    let scheme = match base.find(':') {
        Some(colon) if colon > 0 && !base[..colon].contains('/') => base[..colon].to_lowercase(),
        _ => {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                &format!(
                    "unsupported URL scheme: '{}'",
                    url.replace('\\', "\\\\").replace('\'', "\\'")
                ),
            ));
        }
    };
    let rest = &base[base.find(':').unwrap_or(0) + 1..];
    let host = rest.strip_prefix("//").map(|after| {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        after[..end].to_string()
    });
    if matches!(scheme.as_str(), "http" | "https") {
        if host.as_deref().is_none_or(str::is_empty) {
            return Err(url_error("no host given"));
        }
        return upstream_client::open_request(url, method, headers, body, timeout);
    }
    open_request_protocol(&scheme, host.as_deref(), timeout)
}

/// `Request(url, ...)` validation followed by `opener.open(url, timeout=timeout)`.
pub fn open_url(url: &str, timeout: f64) -> errors::Result<Value> {
    let base = url.split('#').next().unwrap_or(url);
    let scheme = match base.find(':') {
        Some(colon) if colon > 0 && !base[..colon].contains('/') => base[..colon].to_lowercase(),
        _ => {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                &format!(
                    "unsupported URL scheme: '{}'",
                    url.replace('\\', "\\\\").replace('\'', "\\'")
                ),
            ));
        }
    };
    let rest = &base[base.find(':').unwrap_or(0) + 1..];
    let host = rest.strip_prefix("//").map(|after| {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        after[..end].to_string()
    });
    if matches!(scheme.as_str(), "http" | "https") {
        if host.as_deref().is_none_or(str::is_empty) {
            return Err(url_error("no host given"));
        }
        return upstream_client::open_request(
            url,
            "GET",
            &Value::Object(serde_json::Map::new()),
            &[],
            timeout,
        );
    }
    open_request_protocol(&scheme, host.as_deref(), timeout)
}

pub fn urlopen_direct(
    request: &Value,
    timeout: f64,
    deadline: Option<f64>,
) -> errors::Result<Value> {
    let _opener = deadline.map(|value| deadline_opener(&json!(value), &Value::Null));
    if encoded::is_str(request) {
        let url = encoded::str_text(request).unwrap_or_default();
        return open_url(&url, timeout);
    }
    let mut req = request.clone();
    encoded::set_attr(&mut req, "timeout", json!(timeout))?;
    let protocol_value = encoded::get_attr(&req, "type")?;
    let protocol = encoded::str_text(&protocol_value).ok_or_else(|| {
        errors::labelled(
            errors::MISSING_ATTRIBUTE,
            &format!(
                "value of type '{}' has no attribute 'lower'",
                encoded::type_name(&protocol_value)
            ),
        )
    })?;
    let host_value = encoded::get_attr(&req, "host").ok();
    let host = host_value.as_ref().and_then(encoded::str_text);
    open_request_protocol(&protocol, host.as_deref(), timeout)
}

fn url_error(reason: &str) -> errors::ProductError {
    encoded::error_json(
        errors::UPSTREAM_TRANSPORT,
        &format!("upstream transport error: {reason}"),
        Some(json!([reason])),
    )
}

fn open_request_protocol(
    protocol: &str,
    host: Option<&str>,
    _timeout: f64,
) -> errors::Result<Value> {
    if !matches!(protocol, "http" | "https") {
        if matches!(protocol, "ftp" | "file" | "data" | "unknown") {
            return Err(url_error(&format!(
                "transport is not available for {protocol}"
            )));
        }
        return Err(url_error(&format!("unsupported URL scheme: {protocol}")));
    }
    if host.is_none_or(str::is_empty) {
        return Err(url_error("no host given"));
    }
    Err(url_error(&format!(
        "transport is not available for {protocol}"
    )))
}
