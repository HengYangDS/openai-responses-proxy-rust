# Design

## Context

`rust/crates/runtime/src/errors.rs` defines 26 public string constants such as `INVALID_VALUE = "InvalidValueError"` and a `ProductError` whose `Labelled` and `Encoded` forms store the class as `String`. Constructors accept `&str`. `ProductError::parse` reads wire text back into a `ProductError`, but a repository search finds it only in its own unit tests. The relay helper `encoded::error_json(kind: &str, ...)` forwards to `ProductError::encoded`.

## Goals / Non-Goals

**Goals:**

- One typed source for the closed set of error classes, with the exact wire names preserved.
- Removing dead wire-text parsing so the enum is the only way to create a classed error.

**Non-Goals:**

- Changing any wire name, message, or the plain/labelled/encoded forms.
- Reclassifying existing errors or changing how callers test classes.

## Survey

A search over `rust/crates` found `ProductError::parse` only in the errors module tests and every constructor call site passing a class constant except `encoded::error_json`, whose `&str` parameter is passed constants by its two callers.

## Decisions

`ErrorClass` is a `Clone, Copy, Debug, PartialEq, Eq, Hash` enum with `#[non_exhaustive]` and a `const fn as_str` mapping each variant to its current wire name; `Display` writes that name. Each existing constant name becomes a `pub const NAME: ErrorClass = ErrorClass::Variant;`, so call sites keep naming the class once. `ProductError` stores `ErrorClass` in its labelled and encoded forms and `class()` returns the stored wire name or the plain text prefix as before.

`is_class` and `message_of` take `ErrorClass`; plain errors still never match a class, even when their text has a colon prefix that `class()` returns. `encoded::error_json`, `serving::digest::os_error_json` and the protocol class comparison take `ErrorClass` or its string form. `ProductError::parse` and its two tests are removed.

## Risks / Trade-offs

- Changing constructor parameter types is an internal breaking API change; the workspace is the only consumer and the compiler identifies any missed call site.
- A future external wire error with an unknown class string cannot be represented; no current code parses wire text, and adding a parse path later would need an explicit unknown-class policy.
