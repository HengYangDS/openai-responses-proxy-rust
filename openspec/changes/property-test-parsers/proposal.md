# Proposal

## Why

The JSON reader, SSE event parser, SSE frame boundary finder and checksum manifest parser are hand-written byte and character parsers. Existing tests cover examples but not arbitrary inputs; committee P1 calls for property tests with `proptest` as a dev-dependency.

## What Changes

- Add `proptest` as a workspace dev-dependency used by `protocol`, `relay` and `lifecycle`.
- Add property tests: arbitrary bytes never panic the JSON decoder, JSON parser or SSE event parser; JSON strings written as SSE `data` round-trip; a relay frame-boundary scan matches a reference scan for arbitrary buffers; checksum manifests from arbitrary bytes either fail or hold 64-character lowercase hex digests, and generated valid manifests round-trip.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/Cargo.toml`, `rust/Cargo.lock`, the `protocol`, `relay` and `lifecycle` manifests, and their parser test modules.
