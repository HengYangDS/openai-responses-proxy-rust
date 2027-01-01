//! Per-context handler and request-admission counts.

use openai_responses_proxy_rust_runtime::errors;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};

use super::{context, encoded, upstream};

const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "::1"];
const BROWSER_HEADERS: [&str; 4] = [
    "Origin",
    "Sec-Fetch-Site",
    "Sec-Fetch-Mode",
    "Sec-Fetch-Dest",
];

#[derive(Default, Debug)]
struct Admission {
    active_responses: i64,
    active_handlers: i64,
    request_sequence: i64,
}

#[derive(Debug, Default)]
pub(crate) struct AdmissionState {
    inner: Mutex<Admission>,
}

impl AdmissionState {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Admission> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) fn next_request_id(&self) -> i64 {
        let mut state = self.lock();
        state.request_sequence += 1;
        state.request_sequence
    }

    pub(crate) fn snapshot(&self) -> Value {
        let state = self.lock();
        json!({"active_responses": state.active_responses})
    }

    pub(crate) fn begin_handler(self: &Arc<Self>) -> HandlerGuard {
        self.lock().active_handlers += 1;
        HandlerGuard {
            state: Arc::clone(self),
            active: true,
        }
    }

    pub(crate) fn admit_response(self: &Arc<Self>) -> ResponseGuard {
        let mut state = self.lock();
        state.active_responses += 1;
        let active = state.active_responses;
        drop(state);
        ResponseGuard {
            state: Arc::clone(self),
            active: Some(active),
        }
    }
}

pub(crate) fn next_request_id() -> i64 {
    context::current().admission.next_request_id()
}

#[cfg(test)]
pub(crate) fn snapshot() -> Value {
    context::current().admission.snapshot()
}

/// Counts one in-flight handler and releases it on drop.
#[derive(Debug)]
pub struct HandlerGuard {
    state: Arc<AdmissionState>,
    active: bool,
}

impl Drop for HandlerGuard {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            let mut state = self.state.lock();
            state.active_handlers = (state.active_handlers - 1).max(0);
        }
    }
}

/// Counts one admitted response; `release` reports the remaining count and `Drop` releases it.
#[derive(Debug)]
pub(crate) struct ResponseGuard {
    state: Arc<AdmissionState>,
    active: Option<i64>,
}

impl ResponseGuard {
    pub(crate) fn active(&self) -> i64 {
        self.active.unwrap_or(0)
    }

    pub(crate) fn release(mut self) -> i64 {
        self.release_inner()
    }

    fn release_inner(&mut self) -> i64 {
        if self.active.take().is_some() {
            let mut state = self.state.lock();
            state.active_responses = (state.active_responses - 1).max(0);
            return state.active_responses;
        }
        self.state.lock().active_responses
    }
}

impl Drop for ResponseGuard {
    fn drop(&mut self) {
        let _ = self.release_inner();
    }
}

pub(crate) fn admit_response() -> ResponseGuard {
    context::current().admission.admit_response()
}

fn parse_ipv6(text: &str) -> Option<Ipv6Addr> {
    let literal = match text.split_once('%') {
        Some((literal, scope)) if !scope.is_empty() && !scope.contains('%') => literal,
        Some(_) => return None,
        None => text,
    };
    literal.parse::<Ipv6Addr>().ok()
}

pub(crate) fn is_loopback_client(address: &str) -> bool {
    if let Ok(v4) = address.parse::<Ipv4Addr>() {
        return v4.is_loopback();
    }
    let Some(v6) = parse_ipv6(address) else {
        return false;
    };
    if v6 == Ipv6Addr::LOCALHOST {
        return true;
    }
    v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
}

/// Extract the lower-cased hostname from a Host value; `None` when bracketed IPv6 is malformed.
fn url_hostname(host: &str) -> Option<String> {
    let url: String = format!("//{host}")
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let rest = &url[2..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let netloc = &rest[..end];
    if netloc.contains('[') {
        let open = netloc.find('[')?;
        let close_rel = netloc[open + 1..].find(']')?;
        let close = open + 1 + close_rel;
        if netloc[close + 1..].contains('[') {
            return None;
        }
        let after = &netloc[close + 1..];
        if !after.is_empty() && !after.starts_with(':') {
            return None;
        }
        let hostname = &netloc[open + 1..close];
        return Some(hostname.to_lowercase());
    }
    let hostinfo = netloc.rsplit_once('@').map_or(netloc, |(_, tail)| tail);
    let hostname = hostinfo.split(':').next().unwrap_or("");
    Some(hostname.to_lowercase())
}

pub(crate) fn is_local_client(address: &str, headers: &Value) -> errors::Result<bool> {
    if !is_loopback_client(address) {
        return Ok(false);
    }
    for name in BROWSER_HEADERS {
        if upstream::header_present(headers, name)? {
            return Ok(false);
        }
    }
    let host = upstream::header_value(headers, "Host", "")?;
    let host_text = encoded::str_text(&host).unwrap_or_else(|| display_scalar(&host));
    Ok(
        url_hostname(&host_text)
            .is_some_and(|hostname| LOOPBACK_HOSTS.contains(&hostname.as_str())),
    )
}

/// Render a scalar header value as text: `None`, `True`, `False`, a number, or a string; other values use their JSON type name.
fn display_scalar(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => encoded::type_name(other),
    }
}

pub(crate) fn read_bounded_body(
    transport: &dyn super::transport::DownstreamTransport,
    length: i64,
    timeout: f64,
) -> (Option<Vec<u8>>, String) {
    let want = usize::try_from(length).unwrap_or(0);
    match transport.read_request_body(want, timeout) {
        Ok(body) => (Some(body), String::new()),
        Err(reason) => (None, reason.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_responses() -> i64 {
        snapshot()["active_responses"].as_i64().unwrap()
    }

    #[test]
    fn response_guard_releases_once() {
        let start = active_responses();
        let guard = admit_response();
        assert_eq!(guard.active(), start + 1);
        assert_eq!(active_responses(), start + 1);
        assert_eq!(guard.release(), start);
        assert_eq!(active_responses(), start);
    }

    #[test]
    fn response_guard_releases_on_drop() {
        let start = active_responses();
        {
            let guard = admit_response();
            assert_eq!(guard.active(), start + 1);
        }
        assert_eq!(active_responses(), start);
    }

    fn encoded_headers(pairs: &[(&str, &str)]) -> Value {
        json!({"$dict": pairs.iter().map(|(name, value)| json!([name, value])).collect::<Vec<_>>()})
    }

    fn mixed_case(name: &str) -> String {
        name.chars()
            .enumerate()
            .map(|(i, c)| {
                if i % 2 == 0 {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect()
    }

    #[test]
    fn local_client_admission_matches_host_name_in_any_case() {
        for name in ["host", "Host", "HOST", "hOsT"] {
            for value in ["127.0.0.1:8793", "localhost:8793", "[::1]:8793"] {
                let headers = encoded_headers(&[(name, value)]);
                assert!(
                    is_local_client("127.0.0.1", &headers).unwrap(),
                    "{name}: {value}"
                );
            }
        }
    }

    #[test]
    fn local_client_admission_refuses_browser_headers_in_any_name_case() {
        for name in BROWSER_HEADERS {
            for spelling in [name.to_lowercase(), name.to_uppercase(), mixed_case(name)] {
                let headers = encoded_headers(&[("host", "127.0.0.1:8793"), (&spelling, "x")]);
                assert!(
                    !is_local_client("127.0.0.1", &headers).unwrap(),
                    "{spelling}"
                );
            }
        }
    }

    #[test]
    fn local_client_admission_reads_a_plain_object_header_map() {
        let admitted = json!({"host": "127.0.0.1:8793", "accept": "application/json"});
        assert!(is_local_client("127.0.0.1", &admitted).unwrap());
        let browser = json!({"host": "127.0.0.1:8793", "sec-fetch-site": "same-origin"});
        assert!(!is_local_client("127.0.0.1", &browser).unwrap());
    }

    #[test]
    fn local_client_admission_keeps_value_and_address_rules() {
        assert!(
            !is_local_client("127.0.0.1", &encoded_headers(&[("host", "example.com")])).unwrap()
        );
        assert!(!is_local_client("127.0.0.1", &encoded_headers(&[])).unwrap());
        assert!(
            !is_local_client(
                "192.168.1.10",
                &encoded_headers(&[("host", "127.0.0.1:8793")])
            )
            .unwrap()
        );
        assert!(is_local_client("::1", &encoded_headers(&[("host", "[::1]:8793")])).unwrap());
    }
}
