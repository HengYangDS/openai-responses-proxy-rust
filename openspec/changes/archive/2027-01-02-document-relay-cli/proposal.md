# Proposal

## Why

The committee housekeeping item asks to document remaining public items and enable `missing_docs`. The `relay` and `cli` crates have 12 and 45 undocumented public items; documenting them and enabling the lint in these two crates is the first bounded step, leaving `runtime`, `protocol`, `serving` and `lifecycle` for follow-up changes.

## What Changes

- Add doc comments to every public item `missing_docs` reports in the `relay` and `cli` crates.
- Enable `#![deny(missing_docs)]` in `relay/src/lib.rs` and `cli/src/lib.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/transport.rs`, `rust/crates/relay/src/lib.rs`, `rust/crates/cli/src/lib.rs`, `rust/crates/cli/src/cli.rs`, `rust/crates/cli/src/cli/{application,commands,help,json,outcome,presentation}.rs`.
- Documentation and lint configuration only; no behavior or interface changes.
