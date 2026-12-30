# Proposal

## Why

`recovery/execution.rs` (`try_build`) and `recovery/input.rs` (`build_recovery`) implement the same current-turn dialogue recovery twice: sanitize, keep `turn.retained ∪ required`, bounds-check retained indices, re-sanitize, apply the byte budget, and retain dependencies. The audit and the independent review of `recovery-stale-dependencies` noted that a future change to one copy can drift from the other. The two copies already differ in one edge: on malformed `InputDependencies`, `execution` returns `null` dependencies while `input` returns the caller's original value.

## What Changes

- Make `input::build_recovery` the single implementation and have `execution::build_recovery` delegate to it, converting its metrics type. Delete `try_build`.
- Add protocol tests that run both public entry points (`recovery::recover_dialogue` and `recovery::build_recovery`) on the same requests and assert equal recovery body, metrics and dependencies, including a malformed-dependencies case.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal deduplication with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/recovery/execution.rs`, `rust/crates/protocol/src/recovery/input.rs` (no signature change), `rust/crates/protocol/src/recovery.rs` (tests).
- `recover_dialogue` now shares `input::build_recovery`'s sanitizer and refusal path; malformed `InputDependencies` still return `MissingAttributeError`. `input::build_recovery` also keeps the envelope of a literal `$dict`-encoded body instead of dropping every field except `input`, which old `try_build` preserved but `input::build_recovery` previously dropped.
