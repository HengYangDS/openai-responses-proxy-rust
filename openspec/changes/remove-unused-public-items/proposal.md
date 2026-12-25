# Proposal

## Why

A workspace scan for public items that no other code names found eight unreferenced items left by earlier rewrites: the `PublicOutcome` enum, `install_error_with_class`, `ServiceError::is_unavailable`, `PayloadTransaction::rollback_if_prepared`, `transport::with_transport`, `runtime::config::path_buf_join`, `RELEASE_PRINCIPAL`, and `release_title`. The compiler cannot flag unreferenced `pub` items in library crates, so they accumulate without behavior.

## What Changes

- Delete the eight unreferenced public items and their declarations.
- Keep every behavior and public CLI output unchanged.

Out of scope: changing behavior, refactoring callers, and historical decision records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records dead-code removal.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli`, `rust/crates/lifecycle`, `rust/crates/relay`, `rust/crates/runtime`, and this OpenSpec Change.
