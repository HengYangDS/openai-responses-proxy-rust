//! Real HTTP/1.1 upstream client and bounded response body reader.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Method, Request};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use super::clock;
use super::context;
use super::encoded;
use super::upstream::{INCOMPLETE_RESPONSE, UPSTREAM_OUTCOME_UNKNOWN, exchange_deadline};
use super::upstream_handlers::user_agent;
use openai_responses_proxy_rust_runtime::errors;

type UpstreamClient = Client<hyper_rustls::HttpsConnector<HttpConnector>, Full<Bytes>>;

struct ClientState {
    runtime: Runtime,
    client: UpstreamClient,
}

struct ResponseState {
    body: Incoming,
    leftover: Bytes,
    done: bool,
    incomplete_next: bool,
    expected: Option<u64>,
    received: u64,
}

pub(crate) struct UpstreamState {
    client: OnceLock<errors::Result<ClientState>>,
    next_response: AtomicU64,
    responses: Mutex<HashMap<u64, Arc<Mutex<ResponseState>>>>,
    values: Mutex<HashMap<u64, Value>>,
}

impl UpstreamState {
    pub(crate) fn new() -> Self {
        Self {
            client: OnceLock::new(),
            next_response: AtomicU64::new(1),
            responses: Mutex::new(HashMap::new()),
            values: Mutex::new(HashMap::new()),
        }
    }

    fn client(&self) -> errors::Result<&ClientState> {
        match self.client.get_or_init(init_client) {
            Ok(client) => Ok(client),
            Err(error) => Err(error.clone()),
        }
    }
}

fn init_client() -> errors::Result<ClientState> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| errors::labelled(errors::UPSTREAM_TRANSPORT, &error.to_string()))?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    #[cfg(target_os = "linux")]
    let verifier = rustls_platform_verifier::Verifier::new_with_extra_roots(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned(),
        provider.clone(),
    );
    #[cfg(not(target_os = "linux"))]
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone());
    let verifier = verifier
        .map_err(|error| errors::labelled(errors::UPSTREAM_TRANSPORT, &error.to_string()))?;
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| errors::labelled(errors::UPSTREAM_TRANSPORT, &error.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let mut http = HttpConnector::new();
    http.enforce_http(false);
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls)
        .https_or_http()
        .enable_http1()
        .wrap_connector(http);
    let mut builder = Client::builder(TokioExecutor::new());
    builder
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(8)
        .retry_canceled_requests(true);
    let client = builder.build(connector);
    Ok(ClientState { runtime, client })
}

fn url_error(reason: &str) -> errors::ProductError {
    encoded::error_json(
        errors::UPSTREAM_TRANSPORT,
        &format!("upstream transport error: {reason}"),
        Some(json!([reason])),
    )
}

struct ParsedUrl {
    scheme: String,
    host: String,
    port: u16,
    path: String,
}

fn parse_url(url: &str) -> errors::Result<ParsedUrl> {
    let base = url.split('#').next().unwrap_or(url);
    let Some((scheme, rest)) = base.split_once(':') else {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            &format!(
                "unsupported URL scheme: '{}'",
                url.replace('\\', "\\\\").replace('\'', "\\'")
            ),
        ));
    };
    let scheme = scheme.to_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        if matches!(scheme.as_str(), "ftp" | "file" | "data" | "unknown") {
            return Err(url_error(&format!(
                "transport is not available for {scheme}"
            )));
        }
        return Err(url_error(&format!("unsupported URL scheme: {scheme}")));
    }
    let Some(rest) = rest.strip_prefix("//") else {
        return Err(url_error("no host given"));
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let hostinfo = authority
        .rsplit_once('@')
        .map_or(authority, |(_, tail)| tail);
    let (host, port_text) = if let Some(after) = hostinfo.strip_prefix('[') {
        let Some((literal, tail)) = after.split_once(']') else {
            return Err(url_error("invalid IPv6 host in URL"));
        };
        (literal.to_string(), tail.strip_prefix(':').unwrap_or(""))
    } else {
        match hostinfo.split_once(':') {
            Some((host, port)) => (host.to_string(), port),
            None => (hostinfo.to_string(), ""),
        }
    };
    if host.is_empty() {
        return Err(url_error("no host given"));
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let port = if port_text.is_empty() {
        default_port
    } else {
        port_text
            .parse::<u16>()
            .map_err(|_| url_error("invalid port"))?
    };
    let path = if end < rest.len() {
        let tail = &rest[end..];
        if tail.starts_with('?') {
            format!("/{tail}")
        } else {
            tail.to_string()
        }
    } else {
        "/".to_string()
    };
    Ok(ParsedUrl {
        scheme,
        host: host.to_lowercase(),
        port,
        path,
    })
}

fn scalar_text(value: &Value) -> Option<String> {
    encoded::str_text(value).or_else(|| match value {
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(true) => Some("True".to_string()),
        Value::Bool(false) => Some("False".to_string()),
        _ => None,
    })
}

fn request_headers(headers: &Value) -> errors::Result<Vec<(String, String)>> {
    if headers.is_null() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (key, value) in encoded::dict_items(headers)? {
        let name =
            encoded::str_text(&key).ok_or_else(|| encoded::attr_error(&key, "capitalize"))?;
        let value = scalar_text(&value).unwrap_or_default();
        out.push((name, value));
    }
    Ok(out)
}

fn response_value(id: u64, status: i64, headers: Value) -> Value {
    json!({
        "$object": "UpstreamResponse",
        "attrs": {
            "status": status,
            "code": status,
            "headers": headers,
            "$rust_response": id,
        }
    })
}

fn response_id(response: &Value) -> Option<u64> {
    let value = encoded::get_attr(response, "$rust_response").ok()?;
    u64::try_from(encoded::as_int(&value)?).ok()
}

pub(crate) fn is_rust_response(response: &Value) -> bool {
    response_id(response).is_some()
}

pub(crate) fn http_error_response(error: &errors::ProductError) -> Option<Value> {
    let id = error
        .message_of(errors::UPSTREAM_HTTP)?
        .trim()
        .parse::<u64>()
        .ok()?;
    let context = context::current();
    context
        .upstream
        .values
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned()
}

pub(crate) fn open_request(
    url: &str,
    method: &str,
    headers: &Value,
    body: &[u8],
    timeout: f64,
) -> errors::Result<Value> {
    let parsed = parse_url(url)?;
    let relay_context = context::current();
    let state = relay_context.upstream.client()?;
    let host_uri = if parsed.host.contains(':') {
        format!("[{}]", parsed.host)
    } else {
        parsed.host.clone()
    };
    let default_port = if parsed.scheme == "https" { 443 } else { 80 };
    let authority = if parsed.port == default_port {
        host_uri
    } else {
        format!("{host_uri}:{}", parsed.port)
    };
    let uri_text = format!("{}://{authority}{}", parsed.scheme, parsed.path);
    let uri: hyper::Uri = uri_text
        .parse()
        .map_err(|error| url_error(&format!("invalid URL: {error}")))?;
    let method = Method::from_bytes(method.as_bytes())
        .map_err(|error| errors::labelled(errors::INVALID_VALUE, &error.to_string()))?;
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    let mut has_host = false;
    let mut has_user_agent = false;
    let mut has_content_length = false;
    for (name, value) in request_headers(headers)? {
        if name.eq_ignore_ascii_case("host") {
            has_host = true;
        } else if name.eq_ignore_ascii_case("user-agent") {
            has_user_agent = true;
        } else if name.eq_ignore_ascii_case("content-length") {
            has_content_length = true;
        }
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| errors::labelled(errors::INVALID_VALUE, &error.to_string()))?;
        let value = HeaderValue::from_str(&value)
            .map_err(|error| errors::labelled(errors::INVALID_VALUE, &error.to_string()))?;
        builder = builder.header(name, value);
    }
    if !has_host {
        builder = builder.header("Host", authority);
    }
    if !has_user_agent {
        builder = builder.header("User-Agent", user_agent());
    }
    let expects_body = matches!(method.as_str(), "POST" | "PUT" | "PATCH");
    if !has_content_length && (!body.is_empty() || expects_body) {
        builder = builder.header("Content-Length", body.len().to_string());
    }
    let request = builder
        .body(Full::new(Bytes::from(body.to_vec())))
        .map_err(|error| errors::labelled(errors::INVALID_VALUE, &error.to_string()))?;
    let duration = Duration::from_secs_f64(timeout.max(0.000_001));
    let response = state
        .runtime
        .block_on(async { tokio::time::timeout(duration, state.client.request(request)).await });
    let response = match response {
        Err(_) => return Err(url_error("timed out")),
        Ok(Err(error)) if error.is_connect() => return Err(url_error(&error.to_string())),
        Ok(Err(_)) => {
            return Err(errors::labelled(
                UPSTREAM_OUTCOME_UNKNOWN,
                "upstream connection failed after the complete request was sent",
            ));
        }
        Ok(Ok(response)) => response,
    };
    let status = i64::from(response.status().as_u16());
    let mut pairs = Vec::new();
    for (name, value) in response.headers() {
        if let Ok(text) = value.to_str() {
            pairs.push(json!([name.as_str(), text]));
        }
    }
    let headers_value = json!({"$dict": pairs});
    let expected = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    let id = relay_context
        .upstream
        .next_response
        .fetch_add(1, Ordering::SeqCst);
    let value = response_value(id, status, headers_value);
    relay_context
        .upstream
        .values
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, value.clone());
    relay_context
        .upstream
        .responses
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            id,
            Arc::new(Mutex::new(ResponseState {
                body: response.into_body(),
                leftover: Bytes::new(),
                done: false,
                incomplete_next: false,
                expected,
                received: 0,
            })),
        );
    if !(200..300).contains(&status) {
        return Err(errors::labelled(errors::UPSTREAM_HTTP, &id.to_string()));
    }
    Ok(value)
}

pub(crate) fn read_chunk(
    response: &Value,
    deadline: f64,
    max_bytes: i64,
    idle_timeout: Option<f64>,
) -> errors::Result<Vec<u8>> {
    let id = response_id(response).ok_or_else(|| {
        errors::labelled(
            errors::INVALID_TYPE,
            "response is not a Rust upstream response",
        )
    })?;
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
    let relay_context = context::current();
    let client_state = relay_context.upstream.client()?;
    let duration = Duration::from_secs_f64(timeout.max(0.000_001));
    let max = if max_bytes <= 0 {
        usize::MAX
    } else {
        max_bytes as usize
    };
    let entry = relay_context
        .upstream
        .responses
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let result = match entry {
        None => Ok(Vec::new()),
        Some(entry) => {
            let mut state = entry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (|| -> errors::Result<Vec<u8>> {
                if !state.leftover.is_empty() {
                    let take = state.leftover.len().min(max);
                    return Ok(state.leftover.split_to(take).to_vec());
                }
                if state.incomplete_next {
                    state.incomplete_next = false;
                    return Err(errors::labelled(
                        INCOMPLETE_RESPONSE,
                        "upstream body ended before its length",
                    ));
                }
                if state.done {
                    return Ok(Vec::new());
                }
                loop {
                    let frame = client_state.runtime.block_on(async {
                        tokio::time::timeout(duration, state.body.frame()).await
                    });
                    match frame {
                        Err(_) => {
                            return if clock::monotonic() >= deadline {
                                Err(exchange_deadline("upstream exchange body deadline expired"))
                            } else {
                                Err(errors::labelled(
                                    errors::TIMED_OUT,
                                    "upstream read timed out",
                                ))
                            };
                        }
                        Ok(None) => {
                            state.done = true;
                            if let Some(expected) = state.expected
                                && state.received < expected
                            {
                                if state.received == 0 {
                                    return Err(errors::labelled(
                                        INCOMPLETE_RESPONSE,
                                        "upstream body ended before its length",
                                    ));
                                }
                                state.incomplete_next = true;
                            }
                            return Ok(Vec::new());
                        }
                        Ok(Some(Err(error))) => {
                            state.done = true;
                            return Err(errors::labelled(INCOMPLETE_RESPONSE, &error.to_string()));
                        }
                        Ok(Some(Ok(frame))) => {
                            if let Ok(data) = frame.into_data() {
                                if data.is_empty() {
                                    continue;
                                }
                                state.received += data.len() as u64;
                                if data.len() > max {
                                    let head = data.slice(..max);
                                    state.leftover = data.slice(max..);
                                    return Ok(head.to_vec());
                                }
                                return Ok(data.to_vec());
                            }
                        }
                    }
                }
            })()
        }
    };
    if clock::monotonic() >= deadline {
        return Err(exchange_deadline("upstream exchange body deadline expired"));
    }
    result
}

pub(crate) fn close(response: &Value) {
    if let Some(id) = response_id(response) {
        let relay_context = context::current();
        relay_context
            .upstream
            .responses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id);
        relay_context
            .upstream
            .values
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id);
    }
}
