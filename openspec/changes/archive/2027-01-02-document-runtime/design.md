# Design

## Context

Before any crate enabled the lint, `cargo check` with `RUSTFLAGS="-W missing_docs"` reported 578 undocumented public items across six crates. `relay`, `cli` and `protocol` are documented and gated; the `runtime` crate remains, with 97 items: default configuration constants and getters, environment key tables, typed unit accessors, error class aliases, JSON value helpers and product identity helpers.

## Goals / Non-Goals

**Goals:**

- Document every public item in `runtime` and deny future undocumented public items there.
- Keep each doc comment accurate to the item's behavior.

**Non-Goals:**

- Documenting `serving` and `lifecycle` (follow-up changes).
- Changing behavior, defaults or public interfaces.

## Survey

`cargo check --workspace` with `RUSTFLAGS="-W missing_docs"` reported items in `bounded_log.rs`, `config.rs`, `config/{environment,units}.rs`, `errors.rs`, `json_value.rs` and `product_identity.rs`; no other file in the crate was missing docs.

## Decisions

Each item gets a doc comment describing what it is or does, with units for limits and timeouts and the default path rules for directory helpers. `#![deny(missing_docs)]` goes at the top of `runtime/src/lib.rs` for the same reason as in the already documented crates: a crate inheriting `[lints] workspace = true` cannot add crate-specific `[lints.rust]` overrides.

## Risks / Trade-offs

- Future public items in `runtime` must carry docs.
- `missing_docs` checks presence, not accuracy; review compares each doc with its implementation.
