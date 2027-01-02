# Proposal

## Why

The P2 parse-time expansion guard charges an estimate of the encoded value while parsing, but the estimate undercounts two costs: a string with surrogates encodes into a `$codepoints` or `$utf16` wrapper object and array, while `string_payload_bytes` charges only one node per code point; and parse-time vectors (string code points, array items, object entries) grow by doubling, while the estimate charges only their length. A hostile body can therefore expand past `MAX_EXPANDED_REQUEST_BYTES` by roughly two to three times before the post-parse check rejects it.

## What Changes

- `estimated_value_bytes` models the encoded surrogate wrappers and the capacity slack of parse-time vectors (string code points, array items, object entries).
- `parse_json_bounded` and `parse_json_bytes_bounded` charge the same amounts while parsing, stopping early when the budget is exceeded.
- Tests pin the estimate for surrogate strings and growing arrays, and the equality between the incremental charge and the estimate.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/protocol/json/tests.rs`, `rust/crates/protocol/src/replay/projection.rs` (estimate test expectations).
- Requests whose estimated expansion was undercounted are now rejected earlier with `request_expansion_limit`; no request within the budget is refused.
