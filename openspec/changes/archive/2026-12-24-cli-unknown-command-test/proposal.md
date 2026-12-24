# Proposal

## Why

ADR-021 waives the Python `dispatch` "not implemented" error because the original rejects an undeclared command before dispatch. The Rust CLI keeps that same order, but no test pins it: an unknown subcommand is refused in `application::run` before `commands::dispatch` sees it.

## What Changes

- Add one CLI integration test asserting that an unknown subcommand exits with status 2 and prints `unknown command: <name>` to standard error.

Out of scope: product behavior, dispatch code, and release artifacts.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this is a regression test for existing behavior.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/cli.rs` and this OpenSpec Change.
