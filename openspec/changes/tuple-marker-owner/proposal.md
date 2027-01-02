# Proposal

## Why

The committee P2 domain-model item continues past `$bytes -> Bytes`: the product encodes a tuple as the `{"$tuple": [..]}` marker, but construction and unpacking have no single owner. Product code builds the marker by hand in six places and reads it with `get("$tuple").and_then(Value::as_array)` in a dozen places, some of which accept a map with extra keys.

## What Changes

- Add `runtime::json_value::tuple_value` and `runtime::json_value::tuple_items` as the single owner for the `$tuple` marker: build `{"$tuple": [..]}` and read items only from a single-key `{"$tuple": [...]}` object.
- Route the marker constructors (`protocol::replay::tuple`, `protocol::protocol` diagnostics and validation, `protocol::recovery`, `protocol::replay::items`, `relay::downstream::end_to_end_fields`) and unpackers (`relay::exchange`, `relay::exchange_recovery`, `relay::downstream`, `relay::responses`, `relay::sse`, `protocol::replay::projection`, `cli::commands::status`) through that owner.
- Keep `$tuple` truthiness, iteration, equality and repr semantics unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/json_value.rs`, `rust/crates/protocol/src/protocol.rs`, `rust/crates/protocol/src/recovery.rs`, `rust/crates/protocol/src/replay.rs`, `rust/crates/protocol/src/replay/items.rs`, `rust/crates/protocol/src/replay/projection.rs`, `rust/crates/relay/src/relay/downstream.rs`, `rust/crates/relay/src/relay/exchange.rs`, `rust/crates/relay/src/relay/exchange_recovery.rs`, `rust/crates/relay/src/relay/responses.rs`, `rust/crates/relay/src/relay/sse.rs`, `rust/crates/cli/src/cli/commands/status.rs`.
- Unpackers now require the single-key `$tuple` marker shape; extra keys are no longer treated as a tuple.
