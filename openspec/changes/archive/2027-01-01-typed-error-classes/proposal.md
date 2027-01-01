# Proposal

## Why

Product error classes are string constants passed into `ProductError` constructors, so a mistyped class compiles and reaches the wire format. `ProductError::parse` reconstructs an error from wire text but is used only by its own tests. Committee P2 asks for a typed error model with wire parity and removal of test-only parsing.

## What Changes

- Add a closed `ErrorClass` enum in the runtime errors module with one variant per existing class, `as_str`/`Display` returning the exact wire name, and keep the existing constant names as aliases of the variants.
- Make `ProductError::labelled`, `encoded`, `encoded_with_filename`, `is_class`, `message_of`, and the relay `encoded::error_json` helper accept `ErrorClass`; the error representation stores the enum instead of a string.
- Remove `ProductError::parse` and its parse-only tests.
- Pin every class wire name and typed `is_class`/`message_of` behavior with tests.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/errors.rs` (the enum and `ProductError`), plus the
  callers that pass a class through a signature: `rust/crates/relay/src/relay/encoded.rs`
  (`error_json`), `rust/crates/serving/src/serving/digest.rs` (`os_error_json`), and
  `rust/crates/protocol/src/protocol.rs` (comparing the class string).
- Internal Rust API only; wire formats, class names, and messages are unchanged.
