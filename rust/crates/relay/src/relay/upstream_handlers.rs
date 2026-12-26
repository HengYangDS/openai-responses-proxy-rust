//! Upstream header, casefold and opener helpers.

use crate::runtime::errors;
use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::identity;

use super::encoded;

/// The default upstream User-Agent: product slug and version.
pub fn user_agent() -> String {
    format!("{}/{}", identity::PRODUCT_SLUG, identity::VERSION)
}

pub fn header_value(headers: &Value, name: &str, default: &str) -> errors::Result<Value> {
    let normalized = casefold(name);
    for (key, value) in encoded::dict_items(headers)? {
        let key_text =
            encoded::str_text(&key).ok_or_else(|| encoded::attr_error(&key, "casefold"))?;
        if casefold(&key_text) == normalized {
            return Ok(value);
        }
    }
    Ok(Value::String(default.to_string()))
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

fn object(name: &str, attrs: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in attrs {
        map.insert(key.to_string(), value);
    }
    json!({"$object": name, "attrs": map})
}

fn cycle() -> Value {
    json!({"$cycle": true})
}

pub fn deadline_opener(deadline: &Value, context: &Value) -> Value {
    let http_handler = || {
        object(
            "_DeadlineHTTPHandler",
            vec![
                ("_debuglevel", json!(0)),
                ("_deadline", deadline.clone()),
                ("parent", cycle()),
            ],
        )
    };
    let https_handler = || {
        let handler_context = if context.is_null() {
            object("SSLContext", vec![])
        } else {
            context.clone()
        };
        object(
            "_DeadlineHTTPSHandler",
            vec![
                ("_debuglevel", json!(0)),
                ("_context", handler_context),
                ("_deadline", deadline.clone()),
                ("_tls_context", context.clone()),
                ("parent", cycle()),
            ],
        )
    };
    // These error class names are part of the upstream error contract.
    struct UnknownHandler;
    struct HTTPDefaultErrorHandler;
    struct FTPHandler;
    struct FileHandler;
    struct DataHandler;
    struct HTTPErrorProcessor;
    fn class_name<T>() -> &'static str {
        std::any::type_name::<T>()
            .rsplit("::")
            .next()
            .unwrap_or_default()
    }
    let unknown = || object(class_name::<UnknownHandler>(), vec![("parent", cycle())]);
    let default_error = || {
        object(
            class_name::<HTTPDefaultErrorHandler>(),
            vec![("parent", cycle())],
        )
    };
    let ftp = || object(class_name::<FTPHandler>(), vec![("parent", cycle())]);
    let file = || object(class_name::<FileHandler>(), vec![("parent", cycle())]);
    let data = || object(class_name::<DataHandler>(), vec![("parent", cycle())]);
    let refuse_redirect = || object("RefuseRedirectHandler", vec![("parent", cycle())]);
    let error_processor = || {
        object(
            class_name::<HTTPErrorProcessor>(),
            vec![("parent", cycle())],
        )
    };
    let handlers = json!([
        unknown(),
        default_error(),
        ftp(),
        file(),
        data(),
        refuse_redirect(),
        http_handler(),
        https_handler(),
        error_processor(),
    ]);
    let mut handle_open = Map::new();
    handle_open.insert("unknown".to_string(), json!([unknown()]));
    handle_open.insert("ftp".to_string(), json!([ftp()]));
    handle_open.insert("file".to_string(), json!([file()]));
    handle_open.insert("data".to_string(), json!([data()]));
    handle_open.insert("http".to_string(), json!([http_handler()]));
    handle_open.insert("https".to_string(), json!([https_handler()]));
    let handle_error_pairs = json!([
        ["default", [default_error()]],
        [301, [refuse_redirect()]],
        [302, [refuse_redirect()]],
        [303, [refuse_redirect()]],
        [307, [refuse_redirect()]],
        [308, [refuse_redirect()]],
    ]);
    let mut handle_error = Map::new();
    handle_error.insert("http".to_string(), json!({"$dict": handle_error_pairs}));
    let mut process_response = Map::new();
    process_response.insert("http".to_string(), json!([error_processor()]));
    process_response.insert("https".to_string(), json!([error_processor()]));
    let mut process_request = Map::new();
    process_request.insert("http".to_string(), json!([http_handler()]));
    process_request.insert("https".to_string(), json!([https_handler()]));
    let mut attrs = Map::new();
    attrs.insert(
        "addheaders".to_string(),
        json!([{"$tuple": ["User-agent", user_agent()]}]),
    );
    attrs.insert("handlers".to_string(), handlers);
    attrs.insert("handle_open".to_string(), Value::Object(handle_open));
    attrs.insert("handle_error".to_string(), Value::Object(handle_error));
    attrs.insert(
        "process_response".to_string(),
        Value::Object(process_response),
    );
    attrs.insert(
        "process_request".to_string(),
        Value::Object(process_request),
    );
    json!({"$object": "OpenerDirector", "attrs": attrs})
}
