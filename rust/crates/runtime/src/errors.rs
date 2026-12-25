//! Product error classes and the `<class>: <message>` error text format.

use serde_json::{Map, Value};

pub const INVALID_VALUE: &str = "InvalidValueError";
pub const INVALID_TYPE: &str = "InvalidTypeError";
pub const MISSING_ATTRIBUTE: &str = "MissingAttributeError";
pub const INDEX_OUT_OF_RANGE: &str = "IndexOutOfRangeError";
pub const MISSING_KEY: &str = "MissingKeyError";
pub const OUT_OF_RANGE: &str = "OutOfRangeError";
pub const IO: &str = "IoError";
pub const CLIENT_CLOSED: &str = "ClientClosedError";
pub const RUNTIME_STATE: &str = "RuntimeStateError";
pub const TIMED_OUT: &str = "TimedOutError";
pub const ENCODING: &str = "EncodingError";
pub const INVALID_JSON: &str = "InvalidJsonError";
pub const NAME_RESOLUTION: &str = "NameResolutionError";
pub const UPSTREAM_TRANSPORT: &str = "UpstreamTransportError";
pub const UPSTREAM_HTTP: &str = "UpstreamHttpError";
pub const INCOMPLETE_RESPONSE: &str = "IncompleteResponseError";
pub const STREAM_BUFFER_LIMIT: &str = "StreamBufferLimitError";
pub const INSTALL: &str = "InstallError";
pub const PAYLOAD_DIGEST: &str = "PayloadDigestError";
pub const RESPONSE_VALIDATION: &str = "ResponseValidationError";
pub const PROJECTION_REJECTED: &str = "ProjectionRejectedError";
pub const EXCHANGE_DEADLINE: &str = "ExchangeDeadlineError";
pub const DOWNSTREAM_DEADLINE: &str = "DownstreamDeadlineError";
pub const UPSTREAM_OUTCOME_UNKNOWN: &str = "UpstreamOutcomeUnknownError";
pub const RESPONSE_SIZE: &str = "ResponseSizeError";
pub const READ_TIMEOUT_UNAVAILABLE: &str = "ReadTimeoutUnavailableError";
pub const CONFIGURATION: &str = "ConfigurationError";
pub const UNKNOWN: &str = "UnknownError";

/// The error text `"<class>: <message>"`.
pub fn labelled(class: &str, message: &str) -> String {
    format!("{class}: {message}")
}

/// The class label of an error text: `$error.type` for a JSON error, else the text before the first colon.
pub fn class_of(error: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(error)
        && let Some(kind) = value
            .get("$error")
            .and_then(|e| e.get("type"))
            .and_then(Value::as_str)
    {
        return kind.to_string();
    }
    error
        .split_once(':')
        .map_or(error, |(kind, _)| kind)
        .to_string()
}

/// Whether the error text carries the given class label.
pub fn is_class(error: &str, class: &str) -> bool {
    error
        .strip_prefix(class)
        .is_some_and(|rest| rest.starts_with(':'))
}

/// The message after `"<class>: "`, when the error text carries the class.
pub fn message_of<'a>(error: &'a str, class: &str) -> Option<&'a str> {
    error.strip_prefix(class)?.strip_prefix(": ")
}

/// The lone key of a one-entry marker object, if it is one.
pub(super) fn marker(o: &Map<String, Value>) -> Option<(&str, &Value)> {
    if o.len() == 1 {
        let (key, inner) = o.iter().next()?;
        if key.starts_with('$') {
            return Some((key.as_str(), inner));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_of_reads_text_and_json_errors() {
        assert_eq!(class_of("InvalidValueError: bad"), "InvalidValueError");
        assert_eq!(class_of("plain failure"), "plain failure");
        assert_eq!(
            class_of(r#"{"$error":{"type":"IoError","message":"m"}}"#),
            "IoError"
        );
    }

    #[test]
    fn class_checks_and_message_extraction() {
        assert!(is_class("InvalidValueError: bad", INVALID_VALUE));
        assert!(!is_class("InvalidValueErrorX: bad", INVALID_VALUE));
        assert_eq!(
            message_of("InstallError: bad port", INSTALL),
            Some("bad port")
        );
        assert_eq!(message_of("InvalidValueError: bad", INSTALL), None);
        assert_eq!(labelled(INSTALL, "bad"), "InstallError: bad");
    }
}
