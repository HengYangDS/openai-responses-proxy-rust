# Design

## Context

Errors cross crate boundaries as `Result<T, String>`. A plain error is `"<class>: <message>"`; an encoded error is the JSON value `{"$error": {"type": <class>, "message": ..., "args": ...}}`. `runtime::errors` currently holds the class constants and free functions `labelled`, `class_of`, `is_class` and `message_of` that format and parse those strings. Consumers pass the raw string through, format it into logs and HTTP payloads, or match its class by string prefix.

## Goals / Non-Goals

**Goals:**

- One error type, `runtime::errors::ProductError`, used in every `Result` signature across the workspace.
- `Display`, `Debug` and `std::error::Error` on the error type; typed accessors instead of string parsing at call sites.
- Byte-identical wire text for every existing error, so logs, CLI output, HTTP payloads and encoded errors do not change.

**Non-Goals:**

- Splitting the error into one enum variant per class; the class labels stay string constants and `ProductError` keeps the wire text as the source of truth for output.
- Changing error messages, status codes or classifications.
- Replacing the `$error` wire format.

## Decisions

**Representation.** `ProductError` wraps a private enum with three forms:

- `Plain(String)`: unlabelled text such as CLI usage messages and sentinel strings; `Display` prints it unchanged. `class()` returns the text before the first `:` or the whole text, matching the old `class_of`; `message()` returns the text after `": "` when the text has that shape and the whole text otherwise; `is_class` is always `false` and `message_of` always `None`.
- `Labelled { class, message }`: the `<class>: <message>` form; `Display` prints `"{class}: {message}"`.
- `Encoded { class, message, args, filename }`: the `$error` JSON form; `Display` serialises the same JSON object as today with keys `type`, `message`, `args`, `filename` in that order, omitting `args` and `filename` when absent.

**Accessors.** `class(&self) -> &str`, `message(&self) -> &str`, `message_of(&self, class) -> Option<&str>`, `is_class(&self, class) -> bool`, `args(&self) -> Option<&Value>`. `message_of` returns `Some(message)` whenever the class matches, for both labelled and encoded forms; the old free function only handled plain text, so the typed method is strictly more useful.

**Constructors.** `ProductError::plain(text)`, `ProductError::labelled(class, message)`, `ProductError::encoded(class, message, args)` and `ProductError::encoded_with_filename(class, message, args, filename)` for OS errors. The existing `errors::plain` and `errors::labelled` free helpers delegate to them; `From<String>` and `From<&str>` build plain errors. `error_json` returns `ProductError::encoded(...)`; `os_error_json` and `io_error_json` return `ProductError::encoded_with_filename(...)` with the `filename` field.

**Parsing.** `ProductError::parse(text)` turns wire text back into a typed error for the one caller that receives error text from outside the typed pipeline: a `$error` object keeps `type`, `message`, `args` and `filename` and drops other fields; text of the form `"<class>: <message>"` becomes labelled; anything else, including text whose first colon is not followed by a space, is plain.

**Result alias.** `pub type Result<T> = std::result::Result<T, ProductError>` lives in `runtime::errors`. Signatures that already import `errors` use `errors::Result<T>`; files without the import add the crate's existing runtime path (`crate::runtime::errors` in relay, `openai_responses_proxy_rust_runtime::errors` elsewhere).

**Comparison in tests.** `PartialEq<ProductError>` and `PartialEq<str>`, `PartialEq<&str>` and `PartialEq<String>` compare the wire text, so exact-text assertions read the same as before and a plain and a labelled error with the same text are equal.

## Risks / Trade-offs

- The refactor touches almost every Rust file; the compiler and the full test suite verify the mechanical signature changes.
- `Display` on an encoded error serialises JSON on each call; errors are cold paths, so the cost is acceptable.
