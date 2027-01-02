# Proposal

## Why

Complete the committee housekeeping item that documents public items and enables `missing_docs`. `relay`, `cli`, `protocol`, `runtime` and `serving` are documented and gated; the `lifecycle` crate is the last, with 193 undocumented public items across its artifact, command, context, deployment, encoded, generation, native, owned files, projection, records, runtime spec, system tools and transaction modules.

## What Changes

- Add doc comments to every public item `missing_docs` reports in the `lifecycle` crate.
- Enable `#![deny(missing_docs)]` in `lifecycle/src/lib.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/lifecycle/src/lib.rs` and the source files under `rust/crates/lifecycle/src/lifecycle/`.
- Documentation and lint configuration only; no behavior or interface changes.
