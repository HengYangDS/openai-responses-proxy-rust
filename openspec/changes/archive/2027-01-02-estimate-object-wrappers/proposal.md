# Proposal

## Why

The expansion estimate leaves two encoded object wrappers uncharged: `encode_value` wraps an object with a surrogate key as `{"$dict": [[key, value], ...]}` and an object whose keys read like a marker as `{"$object": {...}}`. Neither wrapper node, key nor pair array is counted, so bodies of marker-named keys or surrogate keys are undercounted.

## What Changes

- `estimated_value_bytes` adds the `$dict` wrapper object, key, pairs array and pair arrays for objects with surrogate keys, and the `$object` wrapper object and key for marker-shaped objects.
- The bounded parser charges the same amount when the object closes.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/protocol/encode.rs` (shared marker-name check), `rust/crates/protocol/src/protocol/json/tests.rs`.
