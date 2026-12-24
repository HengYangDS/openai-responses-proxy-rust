# Proposal

## Why

The standalone product still carries code that no product path calls: the `runtime::loopback` module, the `lifecycle::handoff` controller-side handoff module, and the lifecycle facade wrappers that only forwarded to internal modules. DR-0002 replaced lifecycle handoff with bounded stop/start supervision, so these leftovers add surface without behavior.

## What Changes

- Delete `rust/crates/runtime/src/loopback.rs` and its module declaration.
- Delete `rust/crates/lifecycle/src/lifecycle/handoff.rs`, its module declaration, and the unused facade wrappers in `rust/crates/lifecycle/src/lifecycle.rs`.

Out of scope: the serving-domain handoff protocol, behavior changes, and historical decision records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records dead-code removal.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/lib.rs`, `rust/crates/lifecycle/src/lifecycle.rs`, deleted module files, and this OpenSpec Change.
