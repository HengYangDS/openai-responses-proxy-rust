# Design

## Context

`clippy::must_use_candidate` flags functions whose result callers can discard; it reported both `Option`-returning and plain-value functions in this workspace. Seven public enums are exhaustive: an added variant breaks every external `match` instead of forcing a wildcard. `ErrorClass` already carries `#[non_exhaustive]` from `typed-error-classes`.

## Goals / Non-Goals

**Goals:**

- Mark every flagged pure function so dropped results are visible at call sites.
- Make the public enums forward-compatible with new variants.

**Non-Goals:**

- Enabling `clippy::must_use_candidate` in workspace lints (future change; the attribute set is the prerequisite).
- Documentation coverage (`missing_docs`) and module narrowing.

## Survey

`cargo clippy --workspace --locked --offline` with `RUSTFLAGS="-W clippy::must_use_candidate"` reports 156 sites in 46 files (protocol 51, lifecycle 41, runtime 28, serving 23, cli 12, relay 1); one test file (`runtime/src/config/tests.rs`) needed a `let _ =` for its `#[should_panic]` call, making 47 Rust files changed. The flagged functions are getters, constructors, parsers, predicates and a few state or filesystem readers; no trait-impl methods are reported.

## Decisions

The `#[must_use]` attribute is inserted on the line immediately before each flagged function. `#[non_exhaustive]` is added to the seven enum definitions, and the compiler finds any match outside the defining crate that needs a wildcard arm. The one such match is `runtime_spec.rs`: `project()` returns an error for an unknown value source, and `schema_fields()` now names the four projected sources positively (`InstallDir`, `LogDir`, `Port`, `Setting`) so an unknown variant is excluded consistently instead of being treated as a schema field; a `content()` → `read()` → `environment()` round-trip test covers the schema key set. Existing behavior is unchanged; the workspace clippy run and tests check the result.

## Risks / Trade-offs

- `#[must_use]` on functions whose result is intentionally discarded in existing code would produce warnings; the workspace clippy run and tests surface any such site.
- `#[non_exhaustive]` prevents exhaustive matching outside the defining crate; wildcard arms added now must handle only the existing variants and stay behavior-identical.
