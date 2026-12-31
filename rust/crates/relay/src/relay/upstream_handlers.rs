//! Upstream header and casefold helpers.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::Value;

use openai_responses_proxy_rust_runtime::identity;

use super::encoded;

/// The default upstream User-Agent: product slug and version.
pub(crate) fn user_agent() -> String {
    format!("{}/{}", identity::PRODUCT_SLUG, identity::VERSION)
}

pub(crate) fn header_value(headers: &Value, name: &str, default: &str) -> errors::Result<Value> {
    Ok(header_entry(headers, name)?.unwrap_or_else(|| Value::String(default.to_string())))
}

pub(crate) fn header_present(headers: &Value, name: &str) -> errors::Result<bool> {
    Ok(header_entry(headers, name)?.is_some())
}

fn header_entry(headers: &Value, name: &str) -> errors::Result<Option<Value>> {
    let normalized = casefold(name);
    for (key, value) in encoded::dict_items(headers)? {
        let key_text =
            encoded::str_text(&key).ok_or_else(|| encoded::attr_error(&key, "casefold"))?;
        if casefold(&key_text) == normalized {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

/// Case folding for the characters whose folding differs from lower-casing.
fn casefold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        match c {
            '\u{00df}' | '\u{1e9e}' => out.push_str("ss"),
            '\u{017f}' => out.push('s'),
            '\u{03c2}' => out.push('\u{03c3}'),
            '\u{00b5}' => out.push('\u{03bc}'),
            '\u{0587}' => out.push_str("\u{0565}\u{0582}"),
            '\u{1e96}' => out.push_str("h\u{0331}"),
            '\u{1e97}' => out.push_str("t\u{0308}"),
            '\u{1e98}' => out.push_str("w\u{030a}"),
            '\u{1e99}' => out.push_str("y\u{030a}"),
            '\u{1e9a}' => out.push_str("a\u{02be}"),
            '\u{fb00}' => out.push_str("ff"),
            '\u{fb01}' => out.push_str("fi"),
            '\u{fb02}' => out.push_str("fl"),
            '\u{fb03}' => out.push_str("ffi"),
            '\u{fb04}' => out.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => out.push_str("st"),
            other => out.push(other),
        }
    }
    out
}
