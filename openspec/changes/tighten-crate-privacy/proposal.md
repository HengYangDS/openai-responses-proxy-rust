# Proposal

## Why

Committee P1 API hygiene: the relay, serving, lifecycle and cli crates re-export their dependency crates as `pub use ... as protocol/runtime/relay/serving/lifecycle`, so internal modules refer to dependencies through `crate::` facades and downstream crates reach other crates through a chain of re-exports (for example `serving::relay::protocol::...`). Public visibility also leaks across private modules: rustc reports more than 150 `unreachable_pub` items that no external consumer can reach.

## What Changes

- Remove the crate-root dependency re-exports from `relay`, `serving`, `lifecycle` and `cli`; refer to dependency crates by their real names and add the direct `protocol` dependency to `serving` and `lifecycle`.
- Enable `unreachable_pub` as a workspace deny lint and narrow unreachable `pub` items to `pub(crate)`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- Crate roots `rust/crates/{relay,serving,lifecycle,cli}/src/lib.rs`, `rust/Cargo.toml`, `serving` and `lifecycle` manifests, relay modules using the facades, and modules with unreachable public items.
