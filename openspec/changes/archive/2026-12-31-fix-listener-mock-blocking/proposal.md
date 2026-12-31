# Proposal

## Why

The listener integration test `provider_bound_degradation_records_accepted_recovery` intermittently fails with a 502 and `upstream_outcome_unknown`: the mock upstream closed the connection before answering. `mock_upstream` sets its listener to non-blocking; on macOS the accepted socket can inherit the non-blocking flag, so the mock's first `read_line` returns `WouldBlock`, which `unwrap_or(0)` treats as end of file, and the handler drops the connection. This failed two Proof runs on unrelated changes.

## What Changes

- Make the accepted mock upstream connection blocking explicitly before reading the request, so a read that arrives slightly after accept waits for the bytes.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/listener/support.rs`.
