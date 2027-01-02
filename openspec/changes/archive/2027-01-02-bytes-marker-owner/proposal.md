# Proposal

## Why

The committee P2 domain-model item starts with `$bytes -> Bytes`: the product encodes a byte string as the `{"$bytes": [..]}` marker, but the conversion has no single owner. `relay/downstream.rs` and `relay/exchange.rs` each decode the marker differently (one accepts extra keys and silently truncates values past 255), and product code builds the marker by hand in several places.

## What Changes

- Add `runtime::json_value::bytes_value` and `runtime::json_value::bytes_from_value` as the single owner for the `$bytes` marker: encode bytes as `{"$bytes": [u8..]}`, and decode only a single-key `{"$bytes": [...]}` object whose elements are integers 0..=255.
- Route the marker constructors (`protocol::recovery::json::bytes_value`, `protocol::validate_json_response`) and decoders (`relay::downstream`, `relay::exchange`, `lifecycle::runtime_spec` executable path) through that owner.
- Keep `$bytes` truthiness, iteration and equality semantics unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/json_value.rs`, `rust/crates/protocol/src/recovery/json.rs`, `rust/crates/protocol/src/protocol.rs`, `rust/crates/relay/src/relay/downstream.rs`, `rust/crates/relay/src/relay/exchange.rs`, `rust/crates/lifecycle/src/lifecycle/runtime_spec.rs`.
- Strict decoding now refuses `$bytes` objects with extra keys or elements outside 0..=255 instead of truncating or dropping them.
