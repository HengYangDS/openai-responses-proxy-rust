# Proposal

## Why

The archive-head Proof of `release-0-3-4` failed once in `provider_bound_degradation_records_accepted_recovery`: the proxy returned 502 `upstream_outcome_unknown` after the mock upstream in `rust/crates/cli/tests/listener/support.rs` closed a connection. The test harness uses short fixed timeouts (a 15-second mock loop deadline, 5-second mock read timeout, 5-second client read timeout and 10-second connect/health deadlines) that can expire under the parallel workspace test load. The same commit passed on a repeat and the filtered test passed 10 times in a row.

## What Changes

- Remove the fixed 15-second deadline from `mock_upstream`; the mock thread runs until the test sets its stop flag.
- Raise the listener test harness timeouts (mock read timeout, client read timeout, connect and health deadlines) to 30 seconds so scheduling delays under load do not close a connection mid-test.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-harness hardening with no product capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/tests/listener/support.rs` only; no production code changes.
