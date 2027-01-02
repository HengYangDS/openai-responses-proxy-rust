# Proposal

## Why

Continue the committee housekeeping item that documents public items and enables `missing_docs`. After `document-relay-cli`, `document-protocol` and `document-runtime`, the `serving` crate has 117 undocumented public items across its control, digest, entrypoint, identity, inventory, roles, server and transport modules.

## What Changes

- Add doc comments to every public item `missing_docs` reports in the `serving` crate.
- Enable `#![deny(missing_docs)]` in `serving/src/lib.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving/src/lib.rs` and the source files under `rust/crates/serving/src/serving/`.
- Documentation and lint configuration only; no behavior or interface changes.
