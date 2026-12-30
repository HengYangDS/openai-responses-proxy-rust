# Proposal

## Why

Committee P1 harness determinism: every listener test binds `127.0.0.1:0`, reads the port, drops the probe and lets the child bind later, leaving a TOCTOU window where another process can take the port and the child exits early. Separately, the relay `provider_bound_degradation_swaps_in_the_sanitized_body` test reads global relay settings through `build_exchange` without holding `settings::CONFIGURE_LOCK`, racing the settings test that calls `configure`.

## What Changes

- Add `support::start_listener` / `start_listener_configured`: choose a port, write the fixture, spawn the listener, and retry up to five ports when the child exits early or the health check fails; tests use it instead of the probe-then-drop pattern.
- Convert `wait_for_health` into `try_wait_for_health` returning a `Result` used by the retry helper.
- Take `settings::CONFIGURE_LOCK` in the one relay test that calls `build_exchange`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-determinism fix.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/listener/{support.rs,main.rs}` and `rust/crates/relay/src/relay/tests.rs`; test-only.
