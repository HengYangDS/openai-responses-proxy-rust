# Proposal

## Why

The relay now reads its limits from the validated runtime configuration, but only a unit test proves the value is stored. No test proves that a non-default installed configuration value reaches the running listener and changes its behavior.

## What Changes

- Add a CLI integration test that installs a fixture with a non-default `request_body_max_bytes` and sends an oversized request to the listener, asserting the 413 `request_body_rejected` refusal and that no upstream request is made.

Out of scope: product behavior, documentation, and release artifacts.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-only change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/cli.rs` and this OpenSpec Change.
