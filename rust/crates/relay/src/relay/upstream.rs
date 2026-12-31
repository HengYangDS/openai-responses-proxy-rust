//! Upstream response capabilities consumed by the downstream relay.

use serde_json::{Value, json};

use openai_responses_proxy_rust_runtime::errors;

pub(crate) use openai_responses_proxy_rust_runtime::errors::{
    EXCHANGE_DEADLINE, INCOMPLETE_RESPONSE, READ_TIMEOUT_UNAVAILABLE, RESPONSE_SIZE,
    UPSTREAM_OUTCOME_UNKNOWN,
};

pub(crate) fn exchange_deadline(message: &str) -> errors::ProductError {
    errors::labelled(EXCHANGE_DEADLINE, message)
}

pub(crate) use super::upstream_handlers::{header_present, header_value};
pub(crate) use super::upstream_io::{
    ResponseLease, close_quietly, http_error_response, open_request, read_body, read_chunk,
};

pub(crate) fn resolver_status() -> Value {
    json!({
        "threads_started": 0,
        "thread_limit": 0,
        "pending": 0,
        "resolved": 0,
        "failed": 0,
    })
}
