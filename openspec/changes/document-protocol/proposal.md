# Proposal

## Why

Continue the committee housekeeping item that documents public items and enables `missing_docs`. After `document-relay-cli` covered `relay` and `cli`, the `protocol` crate has 114 undocumented public items across its `protocol`, `recovery` and `replay` modules.

## What Changes

- Add doc comments to every public item `missing_docs` reports in the `protocol` crate.
- Enable `#![deny(missing_docs)]` in `protocol/src/lib.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/lib.rs` and the `protocol`, `recovery` and `replay` module files under `rust/crates/protocol/src/`.
- Documentation and lint configuration only; no behavior or interface changes.
