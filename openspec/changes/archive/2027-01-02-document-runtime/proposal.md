# Proposal

## Why

Continue the committee housekeeping item that documents public items and enables `missing_docs`. After `document-relay-cli` and `document-protocol`, the `runtime` crate has 97 undocumented public items across its config, errors, identity, log and JSON value modules.

## What Changes

- Add doc comments to every public item `missing_docs` reports in the `runtime` crate.
- Enable `#![deny(missing_docs)]` in `runtime/src/lib.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/lib.rs`, the `bounded_log`, `config`, `errors`, `json_value`, `product_identity` source files, and `config/environment.rs` and `config/units.rs`.
- Documentation and lint configuration only; no behavior or interface changes.
