# Proposal

## Why

`encode_string` builds a plain string with `points.iter().filter_map(...).collect::<String>()`, and `encode_value` builds each object key the same way. `filter_map` reports a lower size hint of zero, so the `String` grows by doubling from a minimum of eight bytes instead of allocating the exact text length. `string_payload_bytes` charges only the text bytes, undercounting short strings and keys by up to seven bytes and longer ones by up to nearly their full text length (the capacity can approach twice the text length).

## What Changes

- `string_payload_bytes` charges the `String` capacity `text_bytes(len) = len.max(8).next_power_of_two()` for plain strings and keys instead of the exact text length.
- The bounded parser and `estimated_value_bytes` keep the same charge.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/protocol/json/tests.rs`, `rust/crates/protocol/src/replay/projection.rs` (estimate test expectations).
