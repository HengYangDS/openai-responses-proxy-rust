//! IDNA label checks used by upstream name resolution.

use serde_json::json;

use super::encoded;
use crate::runtime::errors;

fn char_escape(c: char) -> String {
    let code = c as u32;
    if code <= 0xff {
        format!("\\x{code:02x}")
    } else if code <= 0xffff {
        format!("\\u{code:04x}")
    } else {
        format!("\\U{code:08x}")
    }
}

fn unicode_encode_error(
    host: &str,
    start: usize,
    end: usize,
    reason: &str,
) -> errors::ProductError {
    let message = if end == start + 1 {
        let ch = host.chars().nth(start).unwrap_or('\0');
        format!(
            "host name cannot be IDNA-encoded: character '{}' at position {start}: {reason}",
            char_escape(ch)
        )
    } else {
        format!(
            "host name cannot be IDNA-encoded at positions {}-{}: {reason}",
            start,
            end.saturating_sub(1)
        )
    };
    encoded::error_json(
        errors::ENCODING,
        &message,
        Some(json!(["idna", host, start, end, reason])),
    )
}

fn punycode_encode(chars: &[char]) -> Vec<u8> {
    const BASE: u64 = 36;
    const TMIN: u64 = 1;
    const TMAX: u64 = 26;
    const SKEW: u64 = 38;
    const DAMP: u64 = 700;
    const INITIAL_BIAS: u64 = 72;
    const INITIAL_N: u64 = 128;
    fn adapt(mut delta: u64, numpoints: u64, first: bool) -> u64 {
        delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / numpoints;
        let mut k = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            k += BASE;
        }
        k + ((BASE - TMIN + 1) * delta) / (delta + SKEW)
    }
    fn digit(d: u64) -> u8 {
        if d < 26 {
            b'a' + d as u8
        } else {
            b'0' + (d - 26) as u8
        }
    }
    let mut output = Vec::new();
    for &c in chars {
        if (c as u32) < 0x80 {
            output.push(c as u8);
        }
    }
    let basic = output.len() as u64;
    let mut h = basic;
    if basic > 0 {
        output.push(b'-');
    }
    let mut n = INITIAL_N;
    let mut delta = 0u64;
    let mut bias = INITIAL_BIAS;
    let total = chars.len() as u64;
    while h < total {
        let m = chars
            .iter()
            .map(|&c| c as u64)
            .filter(|&c| c >= n)
            .min()
            .unwrap_or(n);
        delta = delta.saturating_add((m - n).saturating_mul(h + 1));
        n = m;
        for &c in chars {
            let c = c as u64;
            if c < n {
                delta = delta.saturating_add(1);
            } else if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias {
                        TMIN
                    } else if k >= bias + TMAX {
                        TMAX
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    output.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                output.push(digit(q));
                bias = adapt(delta, h + 1, h == basic);
                delta = 0;
                h += 1;
            }
        }
        delta = delta.saturating_add(1);
        n += 1;
    }
    output
}

fn nameprep_approx(label: &str) -> String {
    let mut out = String::new();
    for ch in label.chars() {
        match ch {
            '\u{00AD}' => {}
            '\u{00DF}' => out.push_str("ss"),
            '\u{03C2}' => out.push('σ'),
            '\u{00B5}' => out.push('μ'),
            _ => out.extend(ch.to_lowercase()),
        }
    }
    out
}

pub(super) fn idna_check(host: &str) -> errors::Result<()> {
    if host.is_empty() {
        return Ok(());
    }
    if host.is_ascii() {
        let labels: Vec<&str> = host.split('.').collect();
        for i in 0..labels.len().saturating_sub(1) {
            if labels[i].is_empty() {
                let offset: usize = labels[..i].iter().map(|l| l.len()).sum::<usize>() + i;
                return Err(unicode_encode_error(
                    host,
                    offset,
                    offset + 1,
                    "label empty",
                ));
            }
        }
        for (i, label) in labels.iter().enumerate() {
            if label.len() >= 64 {
                let offset: usize = labels[..i].iter().map(|l| l.len()).sum::<usize>() + i;
                return Err(unicode_encode_error(
                    host,
                    offset,
                    offset + label.len(),
                    "label too long",
                ));
            }
        }
        return Ok(());
    }
    let mut labels: Vec<&str> = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in host.char_indices() {
        if matches!(ch, '.' | '\u{3002}' | '\u{FF0E}' | '\u{FF61}') {
            labels.push(&host[start..idx]);
            start = idx + ch.len_utf8();
        }
    }
    labels.push(&host[start..]);
    if labels.last().is_some_and(|label| label.is_empty()) {
        labels.pop();
    }
    for (i, label) in labels.iter().enumerate() {
        let offset: usize = labels[..i].iter().map(|l| l.chars().count()).sum::<usize>() + i;
        if label.is_empty() {
            return Err(unicode_encode_error(
                host,
                offset,
                offset + 1,
                "label empty",
            ));
        }
        let length = label.chars().count();
        if label.is_ascii() {
            if length >= 64 {
                return Err(unicode_encode_error(
                    host,
                    offset,
                    offset + length,
                    "label too long",
                ));
            }
            continue;
        }
        let prepared = nameprep_approx(label);
        let prepared_len = prepared.chars().count();
        if prepared.is_ascii() {
            if prepared_len == 0 {
                return Err(unicode_encode_error(
                    host,
                    offset,
                    offset + 1,
                    "label empty",
                ));
            }
            if prepared_len >= 64 {
                return Err(unicode_encode_error(
                    host,
                    offset,
                    offset + prepared_len,
                    "label too long",
                ));
            }
            continue;
        }
        if prepared.to_ascii_lowercase().starts_with("xn--") {
            return Err(unicode_encode_error(
                host,
                offset,
                offset + 4,
                "Label starts with ACE prefix",
            ));
        }
        let prepared_chars: Vec<char> = prepared.chars().collect();
        let puny = punycode_encode(&prepared_chars);
        if 4 + puny.len() >= 64 {
            return Err(unicode_encode_error(
                host,
                offset,
                offset + prepared_len,
                "label too long",
            ));
        }
    }
    Ok(())
}
