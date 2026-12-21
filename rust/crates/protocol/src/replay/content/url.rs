//! Replayable image URL checks: data URLs and `urlsplit` with Python's bracket and port rules.

use serde_json::Value;

use super::super::pyval::{isspace_point, lower_equals, py_lower, py_str_points};

fn b64_value(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// `base64.b64decode(payload, validate=True)` succeeds and returns non-empty bytes.
fn b64_strict_nonempty(points: &[u32]) -> bool {
    let mut bytes = Vec::with_capacity(points.len());
    for &c in points {
        if c > 0x7f {
            return false;
        }
        let b = c as u8;
        if b64_value(b).is_none() && b != b'=' {
            return false;
        }
        bytes.push(b);
    }
    let Some(first_pad) = bytes.iter().position(|&b| b == b'=') else {
        return !bytes.is_empty() && bytes.len() % 4 == 0;
    };
    let n = first_pad;
    if n == 0 || n % 4 == 1 {
        return false;
    }
    let needed = (4 - n % 4) % 4;
    let mut pads = 0usize;
    for &b in &bytes[n..] {
        if b == b'=' {
            pads += 1;
            if pads > needed {
                return false;
            }
        } else {
            return false;
        }
    }
    pads == needed
}

fn partition_at(points: &[u32], sep: u32) -> (&[u32], bool, &[u32]) {
    match points.iter().position(|&c| c == sep) {
        Some(i) => (&points[..i], true, &points[i + 1..]),
        None => (points, false, &[]),
    }
}

fn rpartition_at(points: &[u32], sep: u32) -> (&[u32], bool, &[u32]) {
    match points.iter().rposition(|&c| c == sep) {
        Some(i) => (&points[..i], true, &points[i + 1..]),
        None => (&[], false, points),
    }
}

fn is_scheme_char(c: u32) -> bool {
    matches!(c, 0x61..=0x7a | 0x41..=0x5a | 0x30..=0x39 | 0x2b | 0x2d | 0x2e)
}

fn is_ascii_alpha(c: u32) -> bool {
    matches!(c, 0x41..=0x5a | 0x61..=0x7a)
}

fn is_hex(c: u32) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66)
}

fn split_char(points: &[u32], sep: u32) -> Vec<&[u32]> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, &c) in points.iter().enumerate() {
        if c == sep {
            out.push(&points[start..i]);
            start = i + 1;
        }
    }
    out.push(&points[start..]);
    out
}

fn parse_octet(octet: &[u32]) -> Option<u8> {
    if octet.is_empty() || octet.len() > 3 {
        return None;
    }
    if !octet.iter().all(|&c| (0x30..=0x39).contains(&c)) {
        return None;
    }
    if octet.len() > 1 && octet[0] == 0x30 {
        return None;
    }
    let mut value: u32 = 0;
    for &c in octet {
        value = value * 10 + (c - 0x30);
    }
    (value <= 255).then_some(value as u8)
}

fn ipv4_valid(points: &[u32]) -> bool {
    if points.is_empty() {
        return false;
    }
    let parts = split_char(points, u32::from('.'));
    parts.len() == 4 && parts.iter().all(|p| parse_octet(p).is_some())
}

fn ipv6_valid(points: &[u32]) -> bool {
    let (addr, sep, scope) = partition_at(points, u32::from('%'));
    if sep && (scope.is_empty() || scope.contains(&u32::from('%'))) {
        return false;
    }
    if addr.is_empty() || addr.len() > 45 {
        return false;
    }
    let mut parts: Vec<Vec<u32>> = Vec::new();
    let mut start = 0;
    let mut splits = 0;
    for (i, &c) in addr.iter().enumerate() {
        if c == u32::from(':') && splits < 9 {
            parts.push(addr[start..i].to_vec());
            start = i + 1;
            splits += 1;
        }
    }
    parts.push(addr[start..].to_vec());
    if parts.len() < 3 {
        return false;
    }
    if parts.last().is_some_and(|p| p.contains(&u32::from('.'))) {
        let Some(last) = parts.pop() else {
            return false;
        };
        if !ipv4_valid(&last) {
            return false;
        }
        parts.push(vec![u32::from('0')]);
        parts.push(vec![u32::from('0')]);
    }
    if parts.len() > 9 {
        return false;
    }
    let mut skip_index: Option<usize> = None;
    let end = parts.len().saturating_sub(1);
    for (i, part) in parts.iter().enumerate().take(end).skip(1) {
        if part.is_empty() {
            if skip_index.is_some() {
                return false;
            }
            skip_index = Some(i);
        }
    }
    let (hi, lo): (usize, usize);
    if let Some(skip) = skip_index {
        let mut parts_hi = skip;
        let mut parts_lo = parts.len() - skip - 1;
        if parts[0].is_empty() {
            parts_hi -= 1;
            if parts_hi != 0 {
                return false;
            }
        }
        if parts[parts.len() - 1].is_empty() {
            parts_lo -= 1;
            if parts_lo != 0 {
                return false;
            }
        }
        if parts_hi + parts_lo > 7 {
            return false;
        }
        hi = parts_hi;
        lo = parts_lo;
    } else {
        if parts.len() != 8 {
            return false;
        }
        if parts[0].is_empty() || parts[parts.len() - 1].is_empty() {
            return false;
        }
        hi = parts.len();
        lo = 0;
    }
    let hextet_ok = |h: &[u32]| !h.is_empty() && h.len() <= 4 && h.iter().all(|&c| is_hex(c));
    parts[..hi].iter().all(|p| hextet_ok(p))
        && parts[parts.len() - lo..].iter().all(|p| hextet_ok(p))
}

fn check_bracketed_host(hostname: &[u32]) -> bool {
    if hostname
        .first()
        .is_some_and(|&c| c == u32::from('v') || c == u32::from('V'))
    {
        let mut i = 1;
        while i < hostname.len() && is_hex(hostname[i]) {
            i += 1;
        }
        if i == 1 || i >= hostname.len() || hostname[i] != u32::from('.') {
            return false;
        }
        i += 1;
        return i < hostname.len() && !hostname[i..].contains(&0x0a);
    }
    ipv6_valid(hostname) && !ipv4_valid(hostname)
}

fn check_bracketed_netloc(netloc: &[u32]) -> bool {
    let (_, _, host) = rpartition_at(netloc, u32::from('@'));
    let (before, have_open, bracketed) = partition_at(host, u32::from('['));
    let hostname: &[u32] = if have_open {
        if !before.is_empty() {
            return false;
        }
        let (hostname, _, rest) = partition_at(bracketed, u32::from(']'));
        if !rest.is_empty() && rest[0] != u32::from(':') {
            return false;
        }
        hostname
    } else {
        partition_at(host, u32::from(':')).0
    };
    check_bracketed_host(hostname)
}

fn hostinfo(netloc: &[u32]) -> (Vec<u32>, Option<Vec<u32>>) {
    let (_, _, host) = rpartition_at(netloc, u32::from('@'));
    let (_, have_open, bracketed) = partition_at(host, u32::from('['));
    let (hostname, port) = if have_open {
        let (hostname, _, rest) = partition_at(bracketed, u32::from(']'));
        (hostname, partition_at(rest, u32::from(':')).2)
    } else {
        let (hostname, _, port) = partition_at(host, u32::from(':'));
        (hostname, port)
    };
    let port = if port.is_empty() {
        None
    } else {
        Some(port.to_vec())
    };
    (hostname.to_vec(), port)
}

fn nfkc_points(points: &[u32]) -> Vec<u32> {
    use unicode_normalization::UnicodeNormalization;

    let mut out = Vec::with_capacity(points.len());
    let mut segment = String::new();
    let flush = |segment: &mut String, out: &mut Vec<u32>| {
        if !segment.is_empty() {
            out.extend(segment.nfkc().map(u32::from));
            segment.clear();
        }
    };
    for &p in points {
        match char::from_u32(p) {
            Some(c) => segment.push(c),
            None => {
                flush(&mut segment, &mut out);
                out.push(p);
            }
        }
    }
    flush(&mut segment, &mut out);
    out
}

fn check_netloc(netloc: &[u32]) -> bool {
    if netloc.is_empty() || netloc.iter().all(|&c| c <= 0x7f) {
        return true;
    }
    let n: Vec<u32> = netloc
        .iter()
        .copied()
        .filter(|&c| !matches!(c, 0x40 | 0x3a | 0x23 | 0x3f))
        .collect();
    let normalized = nfkc_points(&n);
    if n == normalized {
        return true;
    }
    !normalized
        .iter()
        .any(|&c| matches!(c, 0x2f | 0x3f | 0x23 | 0x40 | 0x3a))
}

fn port_ok(port: &[u32]) -> bool {
    if port.is_empty() || !port.iter().all(|&c| (0x30..=0x39).contains(&c)) {
        return false;
    }
    let digits: Vec<u32> = port.iter().copied().skip_while(|&c| c == 0x30).collect();
    if digits.len() > 5 {
        return false;
    }
    let mut value: u32 = 0;
    for c in digits {
        value = value * 10 + (c - 0x30);
    }
    value <= 65535
}

/// `urlsplit(value)` succeeds, scheme is http/https, hostname is set and the port is valid.
fn urlsplit_ok(points: &[u32]) -> bool {
    let mut url: Vec<u32> = points.iter().copied().skip_while(|&c| c <= 0x20).collect();
    url.retain(|&c| !matches!(c, 0x09 | 0x0d | 0x0a));
    let mut scheme: Vec<u32> = Vec::new();
    if let Some(i) = url.iter().position(|&c| c == u32::from(':'))
        && i > 0
        && is_ascii_alpha(url[0])
        && url[..i].iter().all(|&c| is_scheme_char(c))
    {
        scheme = py_lower(&url[..i]);
        url = url[i + 1..].to_vec();
    }
    let mut netloc: Vec<u32> = Vec::new();
    if url.len() >= 2 && url[0] == u32::from('/') && url[1] == u32::from('/') {
        let mut delim = url.len();
        for c in [u32::from('/'), u32::from('?'), u32::from('#')] {
            if let Some(w) = url[2..].iter().position(|&x| x == c) {
                delim = delim.min(w + 2);
            }
        }
        netloc = url[2..delim].to_vec();
        let has_open = netloc.contains(&u32::from('['));
        let has_close = netloc.contains(&u32::from(']'));
        if (has_open && !has_close) || (has_close && !has_open) {
            return false;
        }
        if has_open && has_close && !check_bracketed_netloc(&netloc) {
            return false;
        }
    }
    if !check_netloc(&netloc) {
        return false;
    }
    if !lower_equals(&scheme, "http") && !lower_equals(&scheme, "https") {
        return false;
    }
    let (hostname, port) = hostinfo(&netloc);
    if hostname.is_empty() {
        return false;
    }
    port.is_none_or(|p| port_ok(&p))
}

/// Port of `_is_replayable_image_url` (`src/openai_responses_proxy/protocol/replay/content.py:25`).
pub(super) fn is_replayable_image_url(value: &Value) -> bool {
    let Some(points) = py_str_points(value) else {
        return false;
    };
    if points.is_empty() || points.iter().any(|&c| isspace_point(c)) {
        return false;
    }
    if points.len() >= 5 && lower_equals(&points[..5], "data:") {
        let (header, sep, payload) = partition_at(&points, u32::from(','));
        if !sep {
            return false;
        }
        let allowed = [
            "data:image/png;base64",
            "data:image/jpeg;base64",
            "data:image/webp;base64",
            "data:image/gif;base64",
        ];
        if !allowed.iter().any(|a| lower_equals(header, a)) {
            return false;
        }
        return b64_strict_nonempty(payload);
    }
    urlsplit_ok(&points)
}
