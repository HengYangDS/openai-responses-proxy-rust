//! Upstream response capabilities consumed by the downstream relay.

use serde_json::{Value, json};

use crate::runtime::errors;

pub use crate::runtime::errors::{
    EXCHANGE_DEADLINE, INCOMPLETE_RESPONSE, READ_TIMEOUT_UNAVAILABLE, RESPONSE_SIZE,
    UPSTREAM_OUTCOME_UNKNOWN,
};

pub fn exchange_deadline(message: &str) -> errors::ProductError {
    errors::labelled(EXCHANGE_DEADLINE, message)
}

pub use super::upstream_handlers::header_value;
pub use super::upstream_io::{
    ResponseLease, close_quietly, http_error_response, open_request, read_body, read_chunk,
};

pub fn resolver_status() -> Value {
    json!({
        "threads_started": 0,
        "thread_limit": 0,
        "pending": 0,
        "resolved": 0,
        "failed": 0,
    })
}
