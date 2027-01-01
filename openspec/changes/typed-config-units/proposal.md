# Proposal

## Why

Runtime configuration carries a listener port as a bare `i64` and six timeouts as bare `f64` seconds. Callers can pass an unvalidated port or confuse a timeout with another number; committee P2 calls for `Port` and `Duration` newtypes.

## What Changes

- Add `Port` and `Seconds` newtypes in `runtime/src/config/units.rs`; `Port` validates 1..=65535 at construction and `Seconds` validates a finite non-negative value.
- Change `Settings.port` to `Port` and its six timeout fields to `Seconds`; relay settings accessors return `Seconds`, and callers use `.get()`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/config.rs`, new `rust/crates/runtime/src/config/units.rs`, `runtime/src/config/tests.rs`, relay settings and its callers, `lifecycle/src/lifecycle/watchdog.rs`, `lifecycle/src/lifecycle/context.rs`, `serving/src/serving/entrypoint.rs`. `load` keeps its per-key bounds and error messages; the newtypes enforce the type invariant and share `MAX_TCP_PORT`.
