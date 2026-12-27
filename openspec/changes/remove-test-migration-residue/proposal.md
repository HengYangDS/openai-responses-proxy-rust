# Proposal

## Why

The listener test uses `/rust-anything-missing` as its probe for an unrouted path, and `.gitattributes` still carries `rust-anything` generated-file entries for crate directories that no longer exist. `rust-anything` is the migration tool used to port the product and is no longer part of the product; the standalone product should not carry its name or its dead path entries.

## What Changes

- Rename the probe path in the listener test to `/unknown-route`.
- Remove the stale `rust-anything` generated-file entries from `.gitattributes`, keeping the line-ending rule.
- No product code, signature or behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/listener.rs`, `.gitattributes`, and this OpenSpec Change.
