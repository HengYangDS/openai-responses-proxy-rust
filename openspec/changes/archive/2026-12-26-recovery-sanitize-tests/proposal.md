# Proposal

## Why

`protocol::recovery::execution::sanitize` is the shared envelope projection behind request recovery, but it has no direct unit tests. Its refusal branches (`invalid_json`, non-object request, bad `include`, empty or missing `input`, and projection rejection) and its successful normalization (`store` set to `false`, provider bindings removed, encrypted `include` trimmed while other entries stay, and tool-call dependencies carried) are reached only indirectly through `compact_request` and `recover_dialogue`.

## What Changes

- Add direct unit tests for `execution::sanitize` in `protocol::recovery` covering a successful projection and every refusal path.
- Keep production code unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/recovery.rs`, and this OpenSpec Change.
