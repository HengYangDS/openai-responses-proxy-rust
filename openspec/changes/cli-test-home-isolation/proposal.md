# Proposal

## Why

`rust/crates/cli/tests/cli.rs` starts the product binary with inherited environment and real `HOME`. Its four tests only print version, help and usage errors and do not touch a logging or configuration path today, but any future test added to that helper would write to the user's real home (the same class of leak as the relay unit-test log leak fixed on 2026-12-29). The other cli test files already isolate the environment: `native_cli.rs` sets a temporary `HOME` and product home/state directories, and the listener harness uses `env_clear()` with an isolated `log_dir` (it does not set `HOME`, which is safe because the fixture passes explicit install and log directories).

## What Changes

- Give the `cli.rs` binary helper a fresh temporary root per call, clear the inherited environment, set `HOME`, `PATH` and the product home/state variables under that root, and remove the root after the process exits.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-isolation change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/cli.rs` and the OpenSpec change files.
- No product code, CLI output or configuration changes.
