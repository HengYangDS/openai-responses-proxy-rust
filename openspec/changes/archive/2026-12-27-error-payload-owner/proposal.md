# Proposal

## Why

Wire error payloads are built by `protocol::protocol::error_payload` from five relay modules that import the same module under two aliases: `live_response` in four files and `replay_response` in `responses.rs`. Two different `exhausted_payload` functions share one name across crates: `protocol::recovery::exhausted_payload` reports response-failed recovery exhaustion and `relay::sse::exhausted_payload` reports stream pre-content exhaustion, leaving the wire error vocabulary split between the protocol crate and the relay. This is architecture review candidate 4.

## What Changes

- Add two named builders beside `error_payload` in `protocol::protocol`: `recovery_exhausted_payload` for the response-failed recovery exhaustion and `stream_pre_content_exhausted_payload` for the stream pre-content exhaustion.
- Delete `protocol::recovery::exhausted_payload` and `relay::sse::exhausted_payload`; the two callers in `exchange_recovery.rs` and `relay_stream.rs` call the protocol builders directly.
- Import the protocol module under one name `protocol` in every relay module that builds an error payload, replacing the `live_response` and `replay_response` aliases.
- Keep every payload's message, type, code and `attempts` field unchanged; move the recovery payload exact-JSON test beside a matching test for the stream payload in the protocol module.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal error-payload ownership cleanup with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol.rs`, `rust/crates/protocol/src/recovery.rs`, `rust/crates/relay/src/relay/{exchange_recovery,exchange_retry,downstream,relay_stream,responses,sse}.rs`, and this OpenSpec Change.
