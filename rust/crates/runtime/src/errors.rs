//! Product error classes and the typed product error.

use std::fmt;

use serde_json::{Map, Value, json};

/// The closed set of product error classes; each maps to its wire name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorClass {
    /// A value failed validation.
    InvalidValue,
    /// A value has an unsupported type.
    InvalidType,
    /// An encoded object lacks a required attribute.
    MissingAttribute,
    /// An index is outside the available range.
    IndexOutOfRange,
    /// A dictionary lookup lacks the key.
    MissingKey,
    /// A number is outside its accepted range.
    OutOfRange,
    /// A filesystem or stream operation failed.
    Io,
    /// The downstream client closed the connection.
    ClientClosed,
    /// The process is in an unexpected runtime state.
    RuntimeState,
    /// An operation exceeded its deadline.
    TimedOut,
    /// A value could not be encoded or decoded.
    Encoding,
    /// A JSON document could not be parsed.
    InvalidJson,
    /// An upstream transport operation failed.
    UpstreamTransport,
    /// The upstream returned an HTTP error.
    UpstreamHttp,
    /// An upstream response ended before its declared length.
    IncompleteResponse,
    /// Pending stream data exceeded its byte budget.
    StreamBufferLimit,
    /// Installation or upgrade failed.
    Install,
    /// An installed payload digest did not match.
    PayloadDigest,
    /// A response body failed validation.
    ResponseValidation,
    /// A request could not be projected safely.
    ProjectionRejected,
    /// An upstream exchange exceeded its deadline.
    ExchangeDeadline,
    /// A downstream write exceeded its deadline.
    DownstreamDeadline,
    /// An upstream attempt may have been applied.
    UpstreamOutcomeUnknown,
    /// A response exceeded its byte limit.
    ResponseSize,
    /// A read timeout could not be configured.
    ReadTimeoutUnavailable,
    /// Runtime configuration is invalid.
    Configuration,
}

impl ErrorClass {
    /// The exact class name used in wire errors.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidValue => "InvalidValueError",
            Self::InvalidType => "InvalidTypeError",
            Self::MissingAttribute => "MissingAttributeError",
            Self::IndexOutOfRange => "IndexOutOfRangeError",
            Self::MissingKey => "MissingKeyError",
            Self::OutOfRange => "OutOfRangeError",
            Self::Io => "IoError",
            Self::ClientClosed => "ClientClosedError",
            Self::RuntimeState => "RuntimeStateError",
            Self::TimedOut => "TimedOutError",
            Self::Encoding => "EncodingError",
            Self::InvalidJson => "InvalidJsonError",
            Self::UpstreamTransport => "UpstreamTransportError",
            Self::UpstreamHttp => "UpstreamHttpError",
            Self::IncompleteResponse => "IncompleteResponseError",
            Self::StreamBufferLimit => "StreamBufferLimitError",
            Self::Install => "InstallError",
            Self::PayloadDigest => "PayloadDigestError",
            Self::ResponseValidation => "ResponseValidationError",
            Self::ProjectionRejected => "ProjectionRejectedError",
            Self::ExchangeDeadline => "ExchangeDeadlineError",
            Self::DownstreamDeadline => "DownstreamDeadlineError",
            Self::UpstreamOutcomeUnknown => "UpstreamOutcomeUnknownError",
            Self::ResponseSize => "ResponseSizeError",
            Self::ReadTimeoutUnavailable => "ReadTimeoutUnavailableError",
            Self::Configuration => "ConfigurationError",
        }
    }
}

impl fmt::Display for ErrorClass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A value failed validation.
pub const INVALID_VALUE: ErrorClass = ErrorClass::InvalidValue;
/// A value has an unsupported type.
pub const INVALID_TYPE: ErrorClass = ErrorClass::InvalidType;
/// An encoded object lacks a required attribute.
pub const MISSING_ATTRIBUTE: ErrorClass = ErrorClass::MissingAttribute;
/// An index is outside the available range.
pub const INDEX_OUT_OF_RANGE: ErrorClass = ErrorClass::IndexOutOfRange;
/// A dictionary lookup lacks the key.
pub const MISSING_KEY: ErrorClass = ErrorClass::MissingKey;
/// A number is outside its accepted range.
pub const OUT_OF_RANGE: ErrorClass = ErrorClass::OutOfRange;
/// A filesystem or stream operation failed.
pub const IO: ErrorClass = ErrorClass::Io;
/// The downstream client closed the connection.
pub const CLIENT_CLOSED: ErrorClass = ErrorClass::ClientClosed;
/// The process is in an unexpected runtime state.
pub const RUNTIME_STATE: ErrorClass = ErrorClass::RuntimeState;
/// An operation exceeded its deadline.
pub const TIMED_OUT: ErrorClass = ErrorClass::TimedOut;
/// A value could not be encoded or decoded.
pub const ENCODING: ErrorClass = ErrorClass::Encoding;
/// A JSON document could not be parsed.
pub const INVALID_JSON: ErrorClass = ErrorClass::InvalidJson;
/// An upstream transport operation failed.
pub const UPSTREAM_TRANSPORT: ErrorClass = ErrorClass::UpstreamTransport;
/// The upstream returned an HTTP error.
pub const UPSTREAM_HTTP: ErrorClass = ErrorClass::UpstreamHttp;
/// An upstream response ended before its declared length.
pub const INCOMPLETE_RESPONSE: ErrorClass = ErrorClass::IncompleteResponse;
/// Pending stream data exceeded its byte budget.
pub const STREAM_BUFFER_LIMIT: ErrorClass = ErrorClass::StreamBufferLimit;
/// Installation or upgrade failed.
pub const INSTALL: ErrorClass = ErrorClass::Install;
/// An installed payload digest did not match.
pub const PAYLOAD_DIGEST: ErrorClass = ErrorClass::PayloadDigest;
/// A response body failed validation.
pub const RESPONSE_VALIDATION: ErrorClass = ErrorClass::ResponseValidation;
/// A request could not be projected safely.
pub const PROJECTION_REJECTED: ErrorClass = ErrorClass::ProjectionRejected;
/// An upstream exchange exceeded its deadline.
pub const EXCHANGE_DEADLINE: ErrorClass = ErrorClass::ExchangeDeadline;
/// A downstream write exceeded its deadline.
pub const DOWNSTREAM_DEADLINE: ErrorClass = ErrorClass::DownstreamDeadline;
/// An upstream attempt may have been applied.
pub const UPSTREAM_OUTCOME_UNKNOWN: ErrorClass = ErrorClass::UpstreamOutcomeUnknown;
/// A response exceeded its byte limit.
pub const RESPONSE_SIZE: ErrorClass = ErrorClass::ResponseSize;
/// A read timeout could not be configured.
pub const READ_TIMEOUT_UNAVAILABLE: ErrorClass = ErrorClass::ReadTimeoutUnavailable;
/// Runtime configuration is invalid.
pub const CONFIGURATION: ErrorClass = ErrorClass::Configuration;

/// A product result carrying a [`ProductError`].
pub type Result<T> = std::result::Result<T, ProductError>;

/// A product error in one of three wire forms.
#[derive(Clone, Debug)]
pub struct ProductError(Box<Repr>);

#[derive(Clone, Debug, PartialEq)]
enum Repr {
    Plain(String),
    Labelled {
        class: ErrorClass,
        message: String,
    },
    Encoded {
        class: ErrorClass,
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
    pub fn labelled(class: ErrorClass, message: impl Into<String>) -> Self {
        Self(Box::new(Repr::Labelled {
            class,
            message: message.into(),
        }))
    }

    /// The encoded JSON error `{"$error": {"type": class, "message": message, "args": args}}`.
    pub fn encoded(class: ErrorClass, message: impl Into<String>, args: Option<Value>) -> Self {
        Self::encoded_with_filename(class, message, args, None)
    }

    /// An encoded error that also carries the `filename` field of an OS error.
    pub fn encoded_with_filename(
        class: ErrorClass,
        message: impl Into<String>,
        args: Option<Value>,
        filename: Option<String>,
    ) -> Self {
        Self(Box::new(Repr::Encoded {
            class,
            message: message.into(),
            args,
            filename,
        }))
    }

    /// The class label: the encoded `$error.type`, the text before the first colon, or the whole text.
    #[must_use]
    pub fn class(&self) -> &str {
        match self.0.as_ref() {
            Repr::Plain(text) => text.split_once(':').map_or(text, |(kind, _)| kind),
            Repr::Labelled { class, .. } | Repr::Encoded { class, .. } => class.as_str(),
        }
    }

    /// The message: the encoded `$error.message`, the text after `"<class>: "`, or the whole text.
    #[must_use]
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
    #[must_use]
    pub fn message_of(&self, class: ErrorClass) -> Option<&str> {
        match self.0.as_ref() {
            Repr::Labelled {
                class: own,
                message,
            }
            | Repr::Encoded {
                class: own,
                message,
                ..
            } if *own == class => Some(message),
            _ => None,
        }
    }

    /// Whether the error carries the given class label.
    #[must_use]
    pub fn is_class(&self, class: ErrorClass) -> bool {
        match self.0.as_ref() {
            Repr::Plain(_) => false,
            Repr::Labelled { class: own, .. } | Repr::Encoded { class: own, .. } => *own == class,
        }
    }

    /// The structured `args` of an encoded error.
    #[must_use]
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
                error.insert("type".to_string(), json!(class.as_str()));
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
#[must_use]
pub fn labelled(class: ErrorClass, message: &str) -> ProductError {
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
        assert_eq!(plain.message_of(INVALID_VALUE), None);

        // A plain text's colon prefix is not a class label.
        let colon = ProductError::plain("a:b: c");
        assert_eq!(colon.class(), "a");
        assert_eq!(colon.message(), "a:b: c");
        assert!(!colon.is_class(INVALID_VALUE));
        assert!(colon.message_of(ErrorClass::InvalidValue).is_none());

        let labelled = ProductError::labelled(INVALID_VALUE, "bad");
        assert_eq!(labelled.class(), INVALID_VALUE.as_str());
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
        assert_eq!(encoded.class(), UPSTREAM_TRANSPORT.as_str());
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
    fn error_classes_keep_their_wire_names() {
        let cases = [
            (ErrorClass::InvalidValue, INVALID_VALUE, "InvalidValueError"),
            (ErrorClass::InvalidType, INVALID_TYPE, "InvalidTypeError"),
            (
                ErrorClass::MissingAttribute,
                MISSING_ATTRIBUTE,
                "MissingAttributeError",
            ),
            (
                ErrorClass::IndexOutOfRange,
                INDEX_OUT_OF_RANGE,
                "IndexOutOfRangeError",
            ),
            (ErrorClass::MissingKey, MISSING_KEY, "MissingKeyError"),
            (ErrorClass::OutOfRange, OUT_OF_RANGE, "OutOfRangeError"),
            (ErrorClass::Io, IO, "IoError"),
            (ErrorClass::ClientClosed, CLIENT_CLOSED, "ClientClosedError"),
            (ErrorClass::RuntimeState, RUNTIME_STATE, "RuntimeStateError"),
            (ErrorClass::TimedOut, TIMED_OUT, "TimedOutError"),
            (ErrorClass::Encoding, ENCODING, "EncodingError"),
            (ErrorClass::InvalidJson, INVALID_JSON, "InvalidJsonError"),
            (
                ErrorClass::UpstreamTransport,
                UPSTREAM_TRANSPORT,
                "UpstreamTransportError",
            ),
            (ErrorClass::UpstreamHttp, UPSTREAM_HTTP, "UpstreamHttpError"),
            (
                ErrorClass::IncompleteResponse,
                INCOMPLETE_RESPONSE,
                "IncompleteResponseError",
            ),
            (
                ErrorClass::StreamBufferLimit,
                STREAM_BUFFER_LIMIT,
                "StreamBufferLimitError",
            ),
            (ErrorClass::Install, INSTALL, "InstallError"),
            (
                ErrorClass::PayloadDigest,
                PAYLOAD_DIGEST,
                "PayloadDigestError",
            ),
            (
                ErrorClass::ResponseValidation,
                RESPONSE_VALIDATION,
                "ResponseValidationError",
            ),
            (
                ErrorClass::ProjectionRejected,
                PROJECTION_REJECTED,
                "ProjectionRejectedError",
            ),
            (
                ErrorClass::ExchangeDeadline,
                EXCHANGE_DEADLINE,
                "ExchangeDeadlineError",
            ),
            (
                ErrorClass::DownstreamDeadline,
                DOWNSTREAM_DEADLINE,
                "DownstreamDeadlineError",
            ),
            (
                ErrorClass::UpstreamOutcomeUnknown,
                UPSTREAM_OUTCOME_UNKNOWN,
                "UpstreamOutcomeUnknownError",
            ),
            (ErrorClass::ResponseSize, RESPONSE_SIZE, "ResponseSizeError"),
            (
                ErrorClass::ReadTimeoutUnavailable,
                READ_TIMEOUT_UNAVAILABLE,
                "ReadTimeoutUnavailableError",
            ),
            (
                ErrorClass::Configuration,
                CONFIGURATION,
                "ConfigurationError",
            ),
        ];
        for (variant, constant, name) in cases {
            assert_eq!(variant, constant);
            assert_eq!(variant.as_str(), name);
            assert_eq!(variant.to_string(), name);
        }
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
