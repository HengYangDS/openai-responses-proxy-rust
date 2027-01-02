# Design

## Context

Before any crate enabled the lint, `cargo check` with `RUSTFLAGS="-W missing_docs"` reported 578 undocumented public items across six crates. `relay`, `cli`, `protocol` and `runtime` are documented and gated; the `serving` crate remains, with 117 items: lifecycle route bindings, digest and canonical JSON helpers, listener entry points, payload identity and selector types, inventory constants and helpers, internal role flags, the loopback server types and constants, and the connection transport adapter.

## Goals / Non-Goals

**Goals:**

- Document every public item in `serving` and deny future undocumented public items there.
- Keep each doc comment accurate to the item's behavior.

**Non-Goals:**

- Documenting `lifecycle` (follow-up change).
- Changing behavior, limits or public interfaces.

## Survey

`cargo check --workspace` with `RUSTFLAGS="-W missing_docs"` reported items in `control.rs`, `digest.rs`, `entrypoint.rs`, `identity.rs`, `inventory.rs`, `roles.rs`, `server.rs` and `transport.rs`; no other file in the crate was missing docs.

## Decisions

Each item gets a doc comment describing what it is or does, with units for limits and timeouts and the exact error or close behavior where it matters. `#![deny(missing_docs)]` goes at the top of `serving/src/lib.rs` for the same reason as in the already documented crates: a crate inheriting `[lints] workspace = true` cannot add crate-specific `[lints.rust]` overrides.

## Risks / Trade-offs

- Future public items in `serving` must carry docs.
- `missing_docs` checks presence, not accuracy; review compares each doc with its implementation.
