# Proposal

## Why

`protocol::protocol::json::parse_json` and `decode_json_bytes` return `Result<T, ()>`: they reject invalid input with no payload, so every caller turns the error into `Option` or a product error and two `#[expect(clippy::result_unit_err)]` suppressions exist only to silence that shape.

## What Changes

- Return `Option<JVal>` from `parse_json` and `Option<Vec<char>>` from `decode_json_bytes`, and make the private UTF decoders return `Option` too.
- Update the five callers to use `?`, `ok_or_else` or `ok_or` directly and remove both `#[expect(clippy::result_unit_err)]` attributes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal cleanup with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/protocol.rs`, `rust/crates/protocol/src/replay/projection.rs`, `rust/crates/protocol/src/recovery/json.rs`, `rust/crates/relay/src/relay/telemetry.rs`, and this OpenSpec Change.
