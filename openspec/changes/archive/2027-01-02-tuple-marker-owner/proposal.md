# Proposal

## Why

The committee P2 domain-model item continues past `$bytes -> Bytes`: the product encodes a tuple as the `{"$tuple": [..]}` marker, but construction and unpacking have no single owner. Product code builds the marker by hand across `protocol`, `relay` and `lifecycle`, and reads it with `get("$tuple").and_then(Value::as_array)`, which accepts a map with extra keys.

## What Changes

- Add `runtime::json_value::tuple_value` and `runtime::json_value::tuple_items` as the single owner for the `$tuple` marker: build `{"$tuple": [..]}` and read items only from a single-key `{"$tuple": [...]}` object.
- Route the marker constructors and unpackers in `protocol` (`protocol`, `recovery`, `recovery::execution`, `recovery::deps`, `replay`, `replay::items`, `replay::input`, `replay::projection`), `relay` (`downstream`, `exchange`, `exchange_recovery`, `responses`, `sse`), `lifecycle` (`projection`, `projection::purge`, `records::versions`, `generation`, `transaction::completion`, `transaction::execution`) and `cli::commands::status` through that owner.
- Keep `$tuple` truthiness, iteration, equality and repr semantics unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `runtime::json_value`; the `protocol`, `relay`, `lifecycle` and `cli` files listed above.
- Unpackers now require the single-key `$tuple` marker shape; extra keys are no longer treated as a tuple.
