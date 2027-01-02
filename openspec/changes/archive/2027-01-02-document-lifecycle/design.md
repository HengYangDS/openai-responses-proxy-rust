# Design

## Context

Before any crate enabled the lint, `cargo check` with `RUSTFLAGS="-W missing_docs"` reported 578 undocumented public items across six crates. `relay`, `cli`, `protocol`, `runtime` and `serving` are documented and gated; the `lifecycle` crate is the last, with 193 items: artifact and receipt types, command snapshots, installation and runtime contexts, deployment helpers, encoded value helpers, payload generation management, native service adapters and process helpers, owned file rules, payload projection, transaction records and versions, runtime configuration, tool output and transaction accessors.

## Goals / Non-Goals

**Goals:**

- Document every public item in `lifecycle` and deny future undocumented public items there.
- Keep each doc comment accurate to the item's behavior.

**Non-Goals:**

- Changing behavior, file formats or public interfaces.
- Enabling the lint in the workspace manifest (each crate carries the crate-level attribute).

## Survey

`cargo check --workspace` with `RUSTFLAGS="-W missing_docs"` reported items in 20 files under `rust/crates/lifecycle/src/lifecycle/`; no other file in the crate was missing docs.

## Decisions

Each item gets a doc comment describing what it is or does, with units and validation rules where the implementation enforces them, and the exact error or refusal behavior where it matters. `#![deny(missing_docs)]` goes at the top of `lifecycle/src/lib.rs` for the same reason as in the already documented crates: a crate inheriting `[lints] workspace = true` cannot add crate-specific `[lints.rust]` overrides.

## Risks / Trade-offs

- Future public items in `lifecycle` must carry docs.
- `missing_docs` checks presence, not accuracy; review compares each doc with its implementation.
