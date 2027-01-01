# Proposal

## Why

The listener installs no signal handler. On SIGTERM or SIGINT the process terminates immediately, so `server_close` is never called and in-flight connections are cut instead of drained within the existing drain timeout. Committee P2 calls for production signal handling that calls `server_close` and drains.

## What Changes

- Add `signal-hook` as a dependency of `serving` and start a signal thread in `entrypoint::run` that calls `server_close()` on SIGTERM or SIGINT.
- Add a listener integration test that sends SIGTERM to a running listener and checks that it exits successfully and stops listening.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving/Cargo.toml`, `rust/crates/serving/src/serving/entrypoint.rs`, `rust/Cargo.lock`, `rust/crates/cli/tests/listener/main.rs`.
