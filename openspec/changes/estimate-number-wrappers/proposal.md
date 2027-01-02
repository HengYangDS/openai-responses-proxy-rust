# Proposal

## Why

The expansion estimate charges one value node for every parsed number, but `encode_value` wraps integers outside `i64` as `{"$int": "<digits>"}` and non-finite or negative-zero floats as `{"$num": "<text>"}`. A body of 4300-digit integers or repeated `NaN` tokens is undercounted several times over.

## What Changes

- `estimated_value_bytes` adds the encoded `$int` and `$num` wrapper object, key bytes and text bytes for those numbers.
- The bounded parser charges the same amount when it parses such a number.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs` and `rust/crates/protocol/src/protocol/json/tests.rs`.
- Bodies whose expansion was undercounted are rejected earlier with `request_expansion_limit`.
