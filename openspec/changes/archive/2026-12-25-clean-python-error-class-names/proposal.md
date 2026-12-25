# Proposal

## Why

The Rust product still labels its errors with Python exception class names: builtins such as `ValueError`, `TypeError`, `OSError` and `BrokenPipeError`, standard-library classes such as `urllib.error.HTTPError`, `socket.gaierror` and `json.JSONDecodeError`, and product classes written as Python module paths such as `openai_responses_proxy_rust.errors.InstallError`. They reach operational logs (`exception=<label>`), HTTP error `reason` values, CLI problem text and the encoded `$error.type` field. The names are inherited vocabulary, not part of the product's own design, and their literals are repeated across 43 source files.

This change replaces every Python-style error class name with a product-native class name defined once, so the product stops carrying Python exception vocabulary and each class has a single owner.

## What Changes

- Define the closed set of product error class names and the `<class>: <message>` text helpers once in `runtime::errors`.
- Rename every error class the product produces, classifies or logs to a product-native name:
  - builtins to `InvalidValueError`, `InvalidTypeError`, `MissingAttributeError`, `IndexOutOfRangeError`, `MissingKeyError`, `OutOfRangeError`, `IoError`, `ClientClosedError`, `RuntimeStateError`, `TimedOutError`, `EncodingError`, `InvalidJsonError`, `NameResolutionError`;
  - standard-library transport classes to `UpstreamTransportError`, `UpstreamHttpError`, `IncompleteResponseError`;
  - dotted product module paths to bare product classes such as `InstallError`, `PayloadDigestError`, `ResponseValidationError`, `ProjectionRejectedError`, `ExchangeDeadlineError`, `DownstreamDeadlineError`, `UpstreamOutcomeUnknownError`, `ResponseSizeError`, `ReadTimeoutUnavailableError`;
  - the pending-SSE budget error to `StreamBufferLimitError`.
- Replace the duplicated prefix checks (`error_label`, `is_http_error`, `is_client_closed`, `starts_with("OSError:")` and the `InstallError` / `PayloadDigestError` / `ProjectionRejectedError` prefix strips) with helpers from `runtime::errors`.
- Delete the unused Python error-class tables and `failure_summary` / `os_error_detail` helpers in `runtime::errors`.
- Give the `protocol` crate the `runtime` dependency so protocol error classes come from the same owner, and record `runtime` as the base crate in the workspace dependency table and its architecture test.
- Keep every message text, HTTP status, error code, `reason` classification, log field and CLI output unchanged except for the class names.

Breaking change: the class-name labels in `$error.type`, `exception=` log fields and client-visible `reason` values change. Out of scope: message wording, encoded type names such as `NoneType`, the error-string transport itself, and historical records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal vocabulary change with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime`, `rust/crates/protocol`, `rust/crates/relay`, `rust/crates/serving`, `rust/crates/lifecycle`, `rust/crates/cli`, `rust/crates/cli/tests/architecture.rs`, `rust/Cargo.lock`, `README.md`, `docs/architecture/product.md`, and this OpenSpec Change.
