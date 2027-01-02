# Design

## Context

`clippy::must_use_candidate` flags pure functions whose result type is not already `#[must_use]` (it skips `Result` and `Option`). Seven public enums are exhaustive: an added variant breaks every external `match` instead of forcing a wildcard. `ErrorClass` already carries `#[non_exhaustive]` from `typed-error-classes`.

## Goals / Non-Goals

**Goals:**

- Mark every flagged pure function so dropped results are visible at call sites.
- Make the public enums forward-compatible with new variants.

**Non-Goals:**

- Enabling `clippy::must_use_candidate` in workspace lints (future change; the attribute set is the prerequisite).
- Documentation coverage (`missing_docs`) and module narrowing.

## Survey

`cargo clippy --workspace --locked --offline` with `RUSTFLAGS="-W clippy::must_use_candidate"` reports 156 sites in 46 files (protocol 51, lifecycle 41, runtime 28, serving 23, cli 12, relay 1). The flagged functions were pure getters, constructors and predicates; no trait-impl methods are reported.

## Decisions

The `#[must_use]` attribute is inserted on the line immediately before each flagged function. `#[non_exhaustive]` is added to the seven enum definitions, and the compiler finds any match outside the defining crate that needs a wildcard arm. Existing behavior is unchanged; `#[must_use]` can turn a previously discarded call into a warning only in new code, and this workspace denies clippy `all` (which includes `let_underscore_untyped`? not relevant) so tests and callers were checked with the full workspace test run.

## Risks / Trade-offs

- `#[must_use]` on functions whose result is intentionally discarded in existing code would produce warnings; the workspace clippy run and tests surface any such site.
- `#[non_exhaustive]` prevents exhaustive matching outside the defining crate; wildcard arms added now must handle only the existing variants and stay behavior-identical.
