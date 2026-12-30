//! Resolve the upstream that a request path names.

use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub origin: String,
    pub resource: String,
    pub url: String,
}

const AUTHORITY_SAFE: &str = "-._~:[]";
const SEGMENT_SAFE: &str = "-._~";
const NAME_OCTETS: usize = 253;
const PORT_MAX: i64 = 65535;

/// Whether `segment` is already percent-encoded with only unreserved characters and `safe` left literal.
fn is_quoted(segment: &str, safe: &str) -> bool {
    let mut bytes = segment.as_bytes();
    while let Some((&first, rest)) = bytes.split_first() {
        if first.is_ascii_alphanumeric() || matches!(first, b'_' | b'.' | b'-' | b'~') {
            bytes = rest;
            continue;
        }
        let Some(&second) = rest.first() else {
            return false;
        };
        if !first.is_ascii() && safe.is_empty() && second.is_ascii() {
            return false;
        }
        let percent_ok = first == b'%'
            && rest.len() >= 2
            && rest[0].is_ascii_hexdigit()
            && rest[1].is_ascii_hexdigit();
        let safe_ascii = first.is_ascii() && safe.as_bytes().contains(&first);
        if !percent_ok && !safe_ascii {
            return false;
        }
        bytes = &rest[1..];
        if percent_ok {
            bytes = &rest[2..];
        }
    }
    true
}

fn is_allowed_label_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
}

fn numeric_label(label: &str) -> bool {
    if let Some(hex) = label.strip_prefix("0x") {
        return hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    !label.is_empty() && label.chars().all(|c| c.is_ascii_digit())
}

fn name_or_ipv4(host: &str) -> Option<String> {
    let labels: Vec<&str> = host.split('.').collect();
    let last = labels.last()?;
    if numeric_label(last) {
        let address: Ipv4Addr = host.parse().ok()?;
        return (address.to_string() == host).then(|| host.to_string());
    }
    if host.len() > NAME_OCTETS {
        return None;
    }
    if labels.iter().all(|label| {
        !label.is_empty() && label.len() <= 63 && label.chars().all(is_allowed_label_char)
    }) {
        Some(host.to_string())
    } else {
        None
    }
}

fn ipv6(literal: &str) -> Option<String> {
    if literal.contains('%') {
        return None;
    }
    literal
        .parse::<Ipv6Addr>()
        .ok()
        .map(|address| address.to_string())
}

fn canonical_authority(scheme: &str, authority: &str) -> Option<(String, String)> {
    let (host, written, rest) = if let Some(after) = authority.strip_prefix('[') {
        let (literal, rest) = after.split_once(']')?;
        let host = ipv6(literal)?;
        (host.clone(), format!("[{host}]"), format!("]{rest}"))
    } else {
        let (literal, colon_and_port) = authority
            .split_once(':')
            .map_or((authority, ""), |(a, _b)| (a, &authority[a.len()..]));
        let host = name_or_ipv4(&literal.to_lowercase())?;
        (host.clone(), host, colon_and_port.to_string())
    };
    let rest = rest.as_str();
    let rest = rest.strip_prefix(']').unwrap_or(rest);
    let default_port = if scheme == "https" { 443 } else { 80 };
    if rest.is_empty() {
        return Some((host, written));
    }
    if rest == ":" {
        return Some((host, written));
    }
    let digits = rest.strip_prefix(':')?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let significant = digits.trim_start_matches('0');
    let significant = if significant.is_empty() {
        "0"
    } else {
        significant
    };
    if significant.len() > PORT_MAX.to_string().len() {
        return None;
    }
    let port: i64 = significant.parse().ok()?;
    if port <= 0 || port > PORT_MAX {
        return None;
    }
    if port == default_port {
        Some((host, written))
    } else {
        Some((host, format!("{written}:{port}")))
    }
}

/// Split the URL into path, query and whether scheme, netloc or fragment are present.
struct PathParts {
    path: String,
    query: String,
    has_scheme: bool,
    has_netloc: bool,
    has_fragment: bool,
}

fn urlsplit_for_route(value: &str) -> PathParts {
    let cleaned: String = value
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut rest: &str = &cleaned;
    let mut has_scheme = false;
    if let Some(colon) = rest.find(':') {
        let scheme = &rest[..colon];
        let valid = !scheme.is_empty()
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if valid {
            has_scheme = true;
            rest = &rest[colon + 1..];
        }
    }
    let mut has_netloc = false;
    if let Some(after) = rest.strip_prefix("//") {
        has_netloc = true;
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        rest = &after[end..];
    }
    let mut has_fragment = false;
    if let Some((before, _)) = rest.split_once('#') {
        has_fragment = true;
        rest = before;
    }
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (rest.to_string(), String::new()),
    };
    PathParts {
        path,
        query,
        has_scheme,
        has_netloc,
        has_fragment,
    }
}

pub(crate) fn resolve(path: &str) -> Option<Target> {
    let parts = urlsplit_for_route(path);
    if parts.has_scheme || parts.has_netloc || parts.has_fragment {
        return None;
    }
    let segments: Vec<&str> = parts.path.split('/').collect();
    if segments.len() < 4 || !segments[0].is_empty() {
        return None;
    }
    let scheme = segments[1];
    let authority = segments[2];
    let resource = segments[segments.len() - 1];
    let base = &segments[3..segments.len() - 1];
    if !matches!(scheme, "http" | "https") || !matches!(resource, "responses" | "models") {
        return None;
    }
    if !is_quoted(authority, AUTHORITY_SAFE) {
        return None;
    }
    for segment in base {
        if matches!(*segment, "" | "." | "..") || !is_quoted(segment, SEGMENT_SAFE) {
            return None;
        }
    }
    let (host, written) = canonical_authority(scheme, authority)?;
    if scheme == "http" && !matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1") {
        return None;
    }
    let mut origin_parts = vec![format!("{scheme}://{written}")];
    origin_parts.extend(base.iter().map(|s| (*s).to_string()));
    let origin = origin_parts.join("/");
    let query = if parts.query.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.query)
    };
    Some(Target {
        url: format!("{origin}/{resource}{query}"),
        origin,
        resource: resource.to_string(),
    })
}
