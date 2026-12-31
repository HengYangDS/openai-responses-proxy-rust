# Proposal

## Why

The JSON reader, SSE event parser, SSE frame boundary finder and checksum manifest parser are hand-written byte and character parsers. Existing tests cover examples but not arbitrary inputs; committee P1 calls for property tests with `proptest` as a dev-dependency.

## What Changes

- Add `proptest` to workspace dependencies and as a dev-dependency of `protocol`, `relay` and `lifecycle`.
- Add property tests: arbitrary bytes and JSON-shaped or mutated inputs never panic the JSON decoder, JSON parser or SSE event parser; JSON strings and generated JSON values round-trip; estimated `Value` sizes are at least one node per generated value node; a relay frame-boundary scan matches a reference scan on marker-biased buffers and reports the buffer budget; checksum manifests from arbitrary or mutated bytes either fail or hold 64-character lowercase hex digests, valid manifests round-trip, and duplicate names are refused.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/Cargo.toml`, `rust/Cargo.lock`, the `protocol`, `relay` and `lifecycle` manifests, and their parser test modules.
