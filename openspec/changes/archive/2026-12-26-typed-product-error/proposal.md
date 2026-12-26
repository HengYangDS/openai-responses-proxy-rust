# Proposal

## Why

Every crate in the workspace returns `Result<T, String>` for errors. The error value is a formatted string that callers parse back with `class_of`, `is_class` and `message_of`, so the type system cannot tell an error from any other string, errors do not implement `std::error::Error`, and every new producer has to remember the `<class>: <message>` or `$error` JSON wire format. Rust API Guidelines C-GOOD-ERR asks for a meaningful error type that implements `Display`, `Debug` and `std::error::Error`.

## What Changes

- Add `ProductError` to `runtime::errors`: a cloneable error type with plain, labelled (`<class>: <message>`) and encoded (`$error` JSON, optionally with `filename`) forms, `Display`, `std::error::Error`, `class()`, `message()`, `message_of()`, `is_class()` and `args()` accessors, `parse()` for existing wire text, and a `runtime::errors::Result<T>` alias.
- Replace `Result<T, String>` with `Result<T, ProductError>` (or `errors::Result<T>`) in every crate and update the trait and callback signatures that carry error strings.
- Replace the `class_of` / `is_class` / `message_of` string helpers and the `error_label` alias with `ProductError` methods; `error_json` / `os_error_json` / `io_error_json` return `ProductError`.
- Keep the wire text byte-identical: `Display` renders the same `<class>: <message>` or `$error` JSON string that callers receive today.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal type change with no new capability.

### Modified Capabilities

None.

## Impact

- All Rust crates under `rust/crates`, `CHANGELOG.md`, and this OpenSpec Change.
