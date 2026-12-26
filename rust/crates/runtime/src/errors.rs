//! Product error classes and the typed product error.

use std::fmt;

use serde_json::{Map, Value, json};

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

/// A product result carrying a [`ProductError`].
pub type Result<T> = std::result::Result<T, ProductError>;

/// A product error in one of three wire forms.
#[derive(Clone, Debug)]
pub struct ProductError(Box<Repr>);

#[derive(Clone, Debug, PartialEq)]
enum Repr {
    Plain(String),
    Labelled {
        class: String,
        message: String,
    },
    Encoded {
        class: String,
        message: String,
        args: Option<Value>,
        filename: Option<String>,
    },
}

impl ProductError {
    /// An unlabelled error text such as a CLI usage message or a sentinel string.
    pub fn plain(text: impl Into<String>) -> Self {
        Self(Box::new(Repr::Plain(text.into())))
    }

    /// The error text `"<class>: <message>"`.
    pub fn labelled(class: &str, message: impl Into<String>) -> Self {
        Self(Box::new(Repr::Labelled {
            class: class.to_string(),
            message: message.into(),
        }))
    }

    /// The encoded JSON error `{"$error": {"type": class, "message": message, "args": args}}`.
    pub fn encoded(class: &str, message: impl Into<String>, args: Option<Value>) -> Self {
        Self::encoded_with_filename(class, message, args, None)
    }

    /// An encoded error that also carries the `filename` field of an OS error.
    pub fn encoded_with_filename(
        class: &str,
        message: impl Into<String>,
        args: Option<Value>,
        filename: Option<String>,
    ) -> Self {
        Self(Box::new(Repr::Encoded {
            class: class.to_string(),
            message: message.into(),
            args,
            filename,
        }))
    }

    /// Parses a wire error text back into a typed error.
    ///
    /// A `$error` object keeps `type`, `message`, `args` and `filename`; other fields are
    /// dropped. Text of the form `"<class>: <message>"` becomes labelled; anything else is plain.
    pub fn parse(text: &str) -> Self {
        if let Ok(value) = serde_json::from_str::<Value>(text)
            && let Some(error) = value.get("$error")
            && let Some(class) = error.get("type").and_then(Value::as_str)
        {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = error.get("args").cloned();
            let filename = error
                .get("filename")
                .and_then(Value::as_str)
                .map(str::to_string);
            return Self::encoded_with_filename(class, message, args, filename);
        }
        if let Some((class, rest)) = text.split_once(':')
            && let Some(message) = rest.strip_prefix(' ')
        {
            return Self::labelled(class, message);
        }
        Self::plain(text)
    }

    /// The class label: the encoded `$error.type`, the text before the first colon, or the whole text.
    pub fn class(&self) -> &str {
        match self.0.as_ref() {
            Repr::Plain(text) => text.split_once(':').map_or(text, |(kind, _)| kind),
            Repr::Labelled { class, .. } | Repr::Encoded { class, .. } => class,
        }
    }

    /// The message: the encoded `$error.message`, the text after `"<class>: "`, or the whole text.
    pub fn message(&self) -> &str {
        match self.0.as_ref() {
            Repr::Plain(text) => text
                .split_once(':')
                .and_then(|(_, rest)| rest.strip_prefix(' '))
                .unwrap_or(text),
            Repr::Labelled { message, .. } | Repr::Encoded { message, .. } => message,
        }
    }

    /// The message when the error carries the given class.
    pub fn message_of(&self, class: &str) -> Option<&str> {
        match self.0.as_ref() {
            Repr::Labelled {
                class: own,
                message,
            }
            | Repr::Encoded {
                class: own,
                message,
                ..
            } if own == class => Some(message),
            _ => None,
        }
    }

    /// Whether the error carries the given class label.
    pub fn is_class(&self, class: &str) -> bool {
        match self.0.as_ref() {
            Repr::Plain(_) => false,
            Repr::Labelled { class: own, .. } | Repr::Encoded { class: own, .. } => own == class,
        }
    }

    /// The structured `args` of an encoded error.
    pub fn args(&self) -> Option<&Value> {
        match self.0.as_ref() {
            Repr::Encoded { args, .. } => args.as_ref(),
            _ => None,
        }
    }
}

impl ProductError {
    fn wire(&self) -> String {
        match self.0.as_ref() {
            Repr::Plain(text) => text.clone(),
            Repr::Labelled { class, message } => format!("{class}: {message}"),
            Repr::Encoded {
                class,
                message,
                args,
                filename,
            } => {
                let mut error = Map::new();
                error.insert("type".to_string(), json!(class));
                error.insert("message".to_string(), json!(message));
                if let Some(args) = args {
                    error.insert("args".to_string(), args.clone());
                }
                if let Some(filename) = filename {
                    error.insert("filename".to_string(), json!(filename));
                }
                json!({"$error": error}).to_string()
            }
        }
    }
}

impl fmt::Display for ProductError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.wire())
    }
}

impl std::error::Error for ProductError {}

impl PartialEq for ProductError {
    fn eq(&self, other: &Self) -> bool {
        self.wire() == other.wire()
    }
}

impl From<String> for ProductError {
    fn from(text: String) -> Self {
        Self::plain(text)
    }
}

impl From<&str> for ProductError {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

impl PartialEq<str> for ProductError {
    fn eq(&self, other: &str) -> bool {
        self.wire() == other
    }
}

impl PartialEq<&str> for ProductError {
    fn eq(&self, other: &&str) -> bool {
        self.wire() == *other
    }
}

impl PartialEq<String> for ProductError {
    fn eq(&self, other: &String) -> bool {
        self.wire() == *other
    }
}

/// An unlabelled error text.
pub fn plain(text: impl Into<String>) -> ProductError {
    ProductError::plain(text)
}

/// The error text `"<class>: <message>"`.
pub fn labelled(class: &str, message: &str) -> ProductError {
    ProductError::labelled(class, message)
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
    fn class_and_message_read_every_form() {
        let plain = ProductError::plain("plain failure");
        assert_eq!(plain.class(), "plain failure");
        assert_eq!(plain.message(), "plain failure");
        assert!(!plain.is_class(INVALID_VALUE));

        let labelled = ProductError::labelled(INVALID_VALUE, "bad");
        assert_eq!(labelled.class(), INVALID_VALUE);
        assert_eq!(labelled.message(), "bad");
        assert!(labelled.is_class(INVALID_VALUE));
        assert!(!labelled.is_class(INVALID_TYPE));
        assert_eq!(labelled.message_of(INVALID_VALUE), Some("bad"));
        assert_eq!(labelled.message_of(INVALID_TYPE), None);
        assert_eq!(labelled.to_string(), "InvalidValueError: bad");
        assert_eq!(labelled, "InvalidValueError: bad");
        assert_eq!(labelled, String::from("InvalidValueError: bad"));

        let encoded = ProductError::encoded(
            UPSTREAM_TRANSPORT,
            "upstream transport error: no host given",
            Some(json!(["no host given"])),
        );
        assert_eq!(encoded.class(), UPSTREAM_TRANSPORT);
        assert_eq!(encoded.message(), "upstream transport error: no host given");
        assert_eq!(encoded.args(), Some(&json!(["no host given"])));
        assert_eq!(
            encoded.to_string(),
            r#"{"$error":{"type":"UpstreamTransportError","message":"upstream transport error: no host given","args":["no host given"]}}"#
        );
        assert!(encoded.is_class(UPSTREAM_TRANSPORT));
        assert_eq!(
            encoded.message_of(UPSTREAM_TRANSPORT),
            Some("upstream transport error: no host given")
        );
    }

    #[test]
    fn labelled_helper_matches_the_wire_text() {
        assert_eq!(labelled(INSTALL, "bad"), "InstallError: bad");
    }

    #[test]
    fn parse_round_trips_every_form() {
        let plain = ProductError::plain("plain failure");
        assert_eq!(ProductError::parse(&plain.to_string()), plain);

        let labelled = ProductError::labelled(INVALID_VALUE, "bad: worse");
        assert_eq!(ProductError::parse(&labelled.to_string()), labelled);

        let encoded = ProductError::encoded(UPSTREAM_TRANSPORT, "no host", Some(json!([1, "x"])));
        assert_eq!(ProductError::parse(&encoded.to_string()), encoded);

        let with_filename = ProductError::encoded_with_filename(
            IO,
            "cannot open",
            Some(json!([2, "No such file"])),
            Some("/tmp/x".to_string()),
        );
        let parsed = ProductError::parse(&with_filename.to_string());
        assert_eq!(parsed, with_filename);
        assert_eq!(parsed.to_string(), with_filename.to_string());
    }

    #[test]
    fn plain_text_with_colons_keeps_the_whole_message() {
        let error = ProductError::parse("a:b: c");
        assert_eq!(error, "a:b: c");
        assert_eq!(error.class(), "a");
        assert_eq!(error.message(), "a:b: c");
        assert!(!error.is_class("a"));
        assert_eq!(error.message_of("a"), None);
    }

    #[test]
    fn equality_compares_the_wire_text_across_forms() {
        assert_eq!(
            ProductError::plain("InvalidValueError: bad"),
            ProductError::labelled(INVALID_VALUE, "bad")
        );
        assert_ne!(
            ProductError::labelled(INVALID_VALUE, "bad"),
            ProductError::labelled(INVALID_VALUE, "other")
        );
    }
}
