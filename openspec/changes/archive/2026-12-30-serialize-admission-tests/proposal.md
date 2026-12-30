# Proposal

## Why

The archive-head Proof of `harden-observability-cli-contract` failed once because the two `admission` unit tests share the process-global response counter and ran concurrently: `response_guard_releases_on_drop` observed 1 instead of 2 (proof log `build/evidence/harden-observability-cli-contract/proof-archive.log.out`).

## What Changes

- Serialise the two `admission::tests` cases with a test-only `Mutex`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-only fix.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/admission.rs` tests only; no production code change.
