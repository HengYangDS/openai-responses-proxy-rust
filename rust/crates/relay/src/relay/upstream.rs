//! Upstream response capabilities consumed by the downstream relay, ported from
//! `relay/upstream.py`.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use serde_json::{Value, json};

use super::clock;
use super::pyobj;

pub const EXCHANGE_DEADLINE: &str =
    "openai_responses_proxy_rust.relay.upstream.ExchangeDeadlineError";
pub const UPSTREAM_OUTCOME_UNKNOWN: &str =
    "openai_responses_proxy_rust.relay.upstream.UpstreamOutcomeUnknownError";
pub const RESPONSE_SIZE: &str = "openai_responses_proxy_rust.relay.upstream.ResponseSizeError";
pub const READ_TIMEOUT_UNAVAILABLE: &str =
    "openai_responses_proxy_rust.relay.upstream.ReadTimeoutUnavailableError";
pub const INCOMPLETE_READ: &str = "http.client.IncompleteRead";

pub fn exchange_deadline(message: &str) -> String {
    format!("{EXCHANGE_DEADLINE}: {message}")
}

pub fn remaining_until(deadline: f64) -> Result<f64, String> {
    let remaining = deadline - clock::monotonic();
    if remaining <= 0.0 {
        return Err(exchange_deadline(
            "upstream exchange deadline expired during connection setup",
        ));
    }
    Ok(remaining)
}

struct Lookup {
    inner: Mutex<LookupInner>,
    condvar: Condvar,
}

struct LookupInner {
    done: bool,
    addresses: Vec<Value>,
    error: Option<String>,
}

type LookupKey = (String, i64);
type LookupMessage = (LookupKey, Arc<Lookup>);
type LookupResult = Result<Vec<Value>, String>;

struct Resolver {
    state: Mutex<ResolverState>,
    idle: Condvar,
    rx: Mutex<Receiver<LookupMessage>>,
    tx: Sender<LookupMessage>,
}

struct ResolverState {
    started: i64,
    resolved: i64,
    failed: i64,
    pending: HashMap<LookupKey, Arc<Lookup>>,
    recent: HashMap<LookupKey, (std::time::Instant, LookupResult)>,
}

const RECENT_LOOKUP_SECONDS: f64 = 10.0;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn resolver() -> &'static Resolver {
    static RESOLVER: OnceLock<Resolver> = OnceLock::new();
    RESOLVER.get_or_init(|| {
        let (tx, rx) = channel();
        Resolver {
            state: Mutex::new(ResolverState {
                started: 0,
                resolved: 0,
                failed: 0,
                pending: HashMap::new(),
                recent: HashMap::new(),
            }),
            idle: Condvar::new(),
            rx: Mutex::new(rx),
            tx,
        }
    })
}

fn gaierror(code: i64, text: &str) -> String {
    pyobj::error_json(
        "socket.gaierror",
        &format!("[Errno {code}] {text}"),
        Some(json!([code, text])),
    )
}

fn platform_gaierror(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if cfg!(target_os = "macos") {
        if lower.contains("nodename nor servname provided") {
            return gaierror(8, "nodename nor servname provided, or not known");
        }
        if lower.contains("temporary failure in name resolution") {
            return gaierror(2, "temporary failure in name resolution");
        }
        if lower.contains("no address associated") {
            return gaierror(7, "no address associated with hostname");
        }
        if lower.contains("non-recoverable failure") {
            return gaierror(3, "non-recoverable failure in name resolution");
        }
        gaierror(8, "nodename nor servname provided, or not known")
    } else {
        if lower.contains("name or service not known") {
            return gaierror(-2, "Name or service not known");
        }
        if lower.contains("temporary failure in name resolution") {
            return gaierror(-3, "Temporary failure in name resolution");
        }
        if lower.contains("no address associated") {
            return gaierror(-5, "No address associated with hostname");
        }
        if lower.contains("non-recoverable failure") {
            return gaierror(-4, "Non-recoverable failure in name resolution");
        }
        gaierror(-2, "Name or service not known")
    }
}

fn address_family(address: &IpAddr) -> i64 {
    match address {
        IpAddr::V4(_) => 2,
        IpAddr::V6(_) => {
            if cfg!(target_os = "macos") {
                30
            } else {
                10
            }
        }
    }
}

fn format_v6(address: &Ipv6Addr) -> String {
    if let Some(v4) = address.to_ipv4_mapped() {
        format!("::ffff:{v4}")
    } else {
        address.to_string()
    }
}

fn addr_tuple(address: &SocketAddr) -> Value {
    let port = i64::from(address.port());
    match address {
        SocketAddr::V4(v4) => json!({"$tuple": [v4.ip().to_string(), port]}),
        SocketAddr::V6(v6) => json!({"$tuple": [format_v6(v6.ip()), port, 0, 0]}),
    }
}

fn address_info(address: &SocketAddr) -> Value {
    let ip = address.ip();
    let family = address_family(&ip);
    json!({"$tuple": [family, 1, 6, "", addr_tuple(address)]})
}

use super::upstream_idna::idna_check;

pub use super::upstream_handlers::{deadline_opener, header_value};
pub use super::upstream_io::{
    close_quietly, http_error_response, open_request, read_body, read_chunk, urlopen_direct,
};

fn lookup_native(host: &str, port: i64) -> Result<Vec<Value>, String> {
    idna_check(host)?;
    if host.contains('\0') {
        return Err("ValueError: getaddrinfo() host must not contain null characters".to_string());
    }
    // Python's getaddrinfo still runs name resolution for an out-of-range port,
    // so keep the lookup pending like the original and report the same gaierror.
    let service = if (0..=65535).contains(&port) {
        port as u16
    } else {
        0
    };
    match (host, service).to_socket_addrs() {
        Ok(addresses) if (0..=65535).contains(&port) => {
            Ok(addresses.map(|a| address_info(&a)).collect())
        }
        Ok(_) => Err(platform_gaierror("nodename nor servname provided")),
        Err(error) if (0..=65535).contains(&port) => Err(platform_gaierror(&error.to_string())),
        Err(_) => Err(platform_gaierror("nodename nor servname provided")),
    }
}

fn worker() {
    let resolver = resolver();
    loop {
        let item = {
            let rx = lock(&resolver.rx);
            rx.recv()
        };
        let Ok((key, lookup)) = item else {
            break;
        };
        let result = lookup_native(&key.0, key.1);
        {
            let mut inner = lock(&lookup.inner);
            match &result {
                Ok(addresses) => inner.addresses = addresses.clone(),
                Err(error) => inner.error = Some(error.clone()),
            }
            inner.done = true;
        }
        {
            let mut state = lock(&resolver.state);
            if state
                .pending
                .get(&key)
                .is_some_and(|current| Arc::ptr_eq(current, &lookup))
            {
                state.pending.remove(&key);
            }
            if result.is_ok() {
                state.resolved += 1;
            } else {
                state.failed += 1;
            }
            state
                .recent
                .insert(key, (std::time::Instant::now(), result.clone()));
            if state.pending.is_empty() {
                resolver.idle.notify_all();
            }
        }
        lookup.condvar.notify_all();
    }
}

fn wait_limits(remaining: f64) -> Result<(), String> {
    if remaining.is_nan() {
        return Err("ValueError: Invalid value NaN (not a number)".to_string());
    }
    if remaining.is_infinite() || (remaining * 1_000_000_000.0).round() > i64::MAX as f64 {
        return Err("OverflowError: timestamp out of range for C PyTime_t".to_string());
    }
    Ok(())
}

fn wait_lookup(lookup: &Arc<Lookup>, deadline: f64) -> Result<Vec<Value>, String> {
    let remaining = remaining_until(deadline)?;
    let mut inner = lock(&lookup.inner);
    if !inner.done {
        wait_limits(remaining)?;
        let timeout = std::time::Duration::from_secs_f64(remaining.max(0.0));
        let (guard, _) = match lookup.condvar.wait_timeout(inner, timeout) {
            Ok(pair) => pair,
            Err(poisoned) => poisoned.into_inner(),
        };
        inner = guard;
        if !inner.done {
            return Err(exchange_deadline(
                "upstream address resolution exceeded the exchange deadline",
            ));
        }
    }
    if let Some(error) = &inner.error {
        return Err(error.clone());
    }
    Ok(inner.addresses.clone())
}

fn resolver_resolve(host: &str, port: i64, deadline: f64) -> Result<Vec<Value>, String> {
    let key = (host.to_string(), port);
    let resolver = resolver();
    let lookup = {
        let mut state = lock(&resolver.state);
        if let Some(existing) = state.pending.get(&key) {
            let existing = Arc::clone(existing);
            drop(state);
            return wait_lookup(&existing, deadline);
        }
        if let Some((at, result)) = state.recent.get(&key) {
            if at.elapsed().as_secs_f64() < RECENT_LOOKUP_SECONDS {
                let result = result.clone();
                drop(state);
                let remaining = remaining_until(deadline)?;
                wait_limits(remaining)?;
                return result;
            }
            state.recent.remove(&key);
        }
        let lookup = Arc::new(Lookup {
            inner: Mutex::new(LookupInner {
                done: false,
                addresses: Vec::new(),
                error: None,
            }),
            condvar: Condvar::new(),
        });
        state.pending.insert(key.clone(), Arc::clone(&lookup));
        let _ = resolver.tx.send((key, Arc::clone(&lookup)));
        if state.started < 4 {
            state.started += 1;
            let _ = std::thread::Builder::new()
                .name("upstream-resolver".to_string())
                .spawn(worker);
        }
        lookup
    };
    wait_lookup(&lookup, deadline)
}

pub fn resolver_status() -> Value {
    let resolver = resolver();
    let mut state = lock(&resolver.state);
    while !state.pending.is_empty() {
        state = match resolver.idle.wait(state) {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
    json!({
        "threads_started": state.started,
        "thread_limit": 4,
        "pending": state.pending.len(),
        "resolved": state.resolved,
        "failed": state.failed,
    })
}

fn is_numeric_address(host: &str) -> Option<IpAddr> {
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        return Some(IpAddr::V4(v4));
    }
    let literal = match host.split_once('%') {
        Some((literal, scope)) if !scope.is_empty() && !scope.contains('%') => literal,
        Some(_) => return None,
        None => host,
    };
    literal.parse::<Ipv6Addr>().ok().map(IpAddr::V6)
}

pub fn resolve(host: &str, port: i64, deadline: f64) -> Result<Vec<Value>, String> {
    let Some(address) = is_numeric_address(host) else {
        return resolver_resolve(host, port, deadline);
    };
    if !(0..=65535).contains(&port) {
        return Err(platform_gaierror("nodename nor servname provided"));
    }
    let socket = match address {
        IpAddr::V4(v4) => SocketAddr::from((v4, port as u16)),
        IpAddr::V6(v6) => SocketAddr::from((v6, port as u16)),
    };
    Ok(vec![address_info(&socket)])
}
