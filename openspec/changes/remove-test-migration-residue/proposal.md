# Proposal

## Why

The listener test uses `/rust-anything-missing` as its probe for an unrouted path. `rust-anything` is the migration tool used to port the product and is no longer part of the product; a test in the standalone product should not carry its name.

## What Changes

- Rename the probe path in the listener test to `/unknown-route`.
- No product code, signature or behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/listener.rs` and this OpenSpec Change.
