# Proposal

## Why

Full Proof runs twice failed the CLI listener integration tests with `Os { code: 49, kind: AddrNotAvailable }` from `TcpStream::connect(("127.0.0.1", port)).unwrap()`. The listener was healthy; the loopback connect failed transiently under load.

## What Changes

- Add a bounded retry helper for loopback connects and use it in `request_raw`.
- Move the listener integration tests and their helpers from `cli.rs` into `tests/listener.rs` so each test file stays within the 500-line code-size gate.

Out of scope: product behavior, listener implementation, and other test harnesses.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-harness reliability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/{cli.rs,listener.rs}` and this OpenSpec Change.
