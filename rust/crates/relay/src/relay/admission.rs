//! Process-local handler and request-admission counts, ported from `relay/admission.py`.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, MutexGuard};

use serde_json::{Value, json};

use super::pyobj;

const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "::1"];
const BROWSER_HEADERS: [&str; 4] = [
    "Origin",
    "Sec-Fetch-Site",
    "Sec-Fetch-Mode",
    "Sec-Fetch-Dest",
];

#[derive(Default)]
struct Admission {
    active_responses: i64,
    active_handlers: i64,
    request_sequence: i64,
}

static STATE: Mutex<Admission> = Mutex::new(Admission {
    active_responses: 0,
    active_handlers: 0,
    request_sequence: 0,
});

fn state() -> MutexGuard<'static, Admission> {
    match STATE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub fn next_request_id() -> i64 {
    let mut state = state();
    state.request_sequence += 1;
    state.request_sequence
}

pub fn snapshot() -> Value {
    let state = state();
    json!({"active_responses": state.active_responses})
}

pub fn response_gate_lock() -> Value {
    json!({"$repr": "lock"})
}

pub fn active_responses() -> i64 {
    state().active_responses
}

pub fn active_handlers() -> i64 {
    state().active_handlers
}

pub fn begin_handler() -> i64 {
    let mut state = state();
    state.active_handlers += 1;
    state.active_handlers
}

pub fn end_handler() -> i64 {
    let mut state = state();
    state.active_handlers = (state.active_handlers - 1).max(0);
    state.active_handlers
}

pub fn admit_response() -> i64 {
    let mut state = state();
    state.active_responses += 1;
    state.active_responses
}

pub fn release_response() -> i64 {
    let mut state = state();
    state.active_responses = (state.active_responses - 1).max(0);
    state.active_responses
}

fn parse_ipv6(text: &str) -> Option<Ipv6Addr> {
    let literal = match text.split_once('%') {
        Some((literal, scope)) if !scope.is_empty() && !scope.contains('%') => literal,
        Some(_) => return None,
        None => text,
    };
    literal.parse::<Ipv6Addr>().ok()
}

pub fn is_loopback_client(address: &str) -> bool {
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

/// `urllib.parse.urlsplit("//" + host).hostname` (lower-cased), None when it has no hostname.
fn url_hostname(host: &str) -> Result<Option<String>, ()> {
    let url: String = format!("//{host}")
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let rest = &url[2..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let netloc = &rest[..end];
    if netloc.contains('[') {
        let Some(open) = netloc.find('[') else {
            return Ok(None);
        };
        let Some(close_rel) = netloc[open + 1..].find(']') else {
            return Err(());
        };
        let close = open + 1 + close_rel;
        if netloc[close + 1..].contains('[') {
            return Err(());
        }
        let after = &netloc[close + 1..];
        if !after.is_empty() && !after.starts_with(':') {
            return Err(());
        }
        let hostname = &netloc[open + 1..close];
        return Ok(Some(hostname.to_lowercase()));
    }
    let hostinfo = netloc.rsplit_once('@').map_or(netloc, |(_, tail)| tail);
    let hostname = hostinfo.split(':').next().unwrap_or("");
    Ok(Some(hostname.to_lowercase()))
}

pub fn is_local_client(address: &str, headers: &Value) -> Result<bool, String> {
    if !is_loopback_client(address) {
        return Ok(false);
    }
    for name in BROWSER_HEADERS {
        if pyobj::contains(headers, name)? {
            return Ok(false);
        }
    }
    let host =
        pyobj::dict_get_opt(headers, "Host")?.unwrap_or_else(|| Value::String(String::new()));
    let host_text = pyobj::str_text(&host).unwrap_or_else(|| py_display(&host));
    Ok(url_hostname(&host_text)
        .ok()
        .flatten()
        .is_some_and(|hostname| LOOPBACK_HOSTS.contains(&hostname.as_str())))
}

/// `str(value)` for the few scalar shapes an f-string can carry.
fn py_display(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => pyobj::type_name(other),
    }
}

pub fn read_bounded_body(handler: &Value, length: i64, timeout: f64) -> Result<Value, String> {
    if let Some(transport) = super::transport::handler_transport(handler) {
        let want = usize::try_from(length).unwrap_or(0);
        return match transport.read_request_body(want, timeout) {
            Ok(body) => Ok(json!([{"$bytes": body}, ""])),
            Err(reason) => Ok(json!([null, reason])),
        };
    }
    let _deadline = super::clock::monotonic() + timeout;
    let connection = pyobj::get_attr(handler, "connection")?;
    // Methods of encoded instances are not carried across the bridge; a value without them
    // fails the same attribute lookup the original makes.
    let previous = pyobj::get_attr(&connection, "gettimeout")?;
    let mut body: Vec<u8> = Vec::new();
    let mut remaining_length = length;
    let reader = pyobj::get_attr(handler, "rfile")?;
    let _ = previous;
    while (body.len() as i64) < length {
        let remaining = _deadline - super::clock::monotonic();
        if remaining <= 0.0 {
            return Ok(json!([null, "request_body_timeout"]));
        }
        let want = remaining_length.min(64 * 1024);
        let chunk = read1(&reader, want)?;
        if chunk.is_empty() {
            return Ok(json!([null, "incomplete_request_body"]));
        }
        remaining_length -= chunk.len() as i64;
        body.extend_from_slice(&chunk);
    }
    if super::clock::monotonic() >= _deadline {
        return Ok(json!([null, "request_body_timeout"]));
    }
    Ok(json!([{"$bytes": body}, ""]))
}

fn read1(reader: &Value, want: i64) -> Result<Vec<u8>, String> {
    // A bridge value cannot carry a live stream; the socket reader itself has no data here.
    let _ = (reader, want);
    Err(pyobj::attr_error(reader, "read1"))
}
