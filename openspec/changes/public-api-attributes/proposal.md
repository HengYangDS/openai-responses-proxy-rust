# Proposal

## Why

The committee's P2 housekeeping asks for `must_use` and `non_exhaustive` on the public API. Clippy's `must_use_candidate` reports 156 pure functions whose return value callers can silently discard, and seven public enums can gain variants without a compile error in downstream matches.

## What Changes

- Add `#[must_use]` to every function that `clippy::must_use_candidate` reports across the workspace.
- Add `#[non_exhaustive]` to the public enums that lack it (`Strategy`, `LineRead`, `DictRef`, `EnvironmentValue`, `JVal`, `ParseFailure`, `ServiceError`), adding wildcard match arms where another crate matches them.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- Rust source under `rust/crates/{runtime,protocol,relay,serving,lifecycle,cli}`; no behavior, wire format, or CLI output changes.
