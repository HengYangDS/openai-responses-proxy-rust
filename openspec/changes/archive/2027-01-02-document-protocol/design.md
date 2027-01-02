# Design

## Context

`cargo check` with `RUSTFLAGS="-W missing_docs"` reported 578 undocumented public items across six crates. `relay` and `cli` are documented and gated by `document-relay-cli`; the `protocol` crate remains, with 114 items in its public `protocol`, `recovery` and `replay` modules (enum variants and struct fields, parser and encoding entry points, item classification and projection types).

## Goals / Non-Goals

**Goals:**

- Document every public item in `protocol` and deny future undocumented public items there.
- Keep each doc comment accurate to the item's behavior.

**Non-Goals:**

- Documenting `runtime`, `serving` and `lifecycle` (follow-up changes) or narrowing public modules.
- Changing behavior, type layout or wire formats.

## Survey

`cargo check --workspace` with `RUSTFLAGS="-W missing_docs"` reported items in `protocol.rs`, `protocol/{json,encode}.rs`, `recovery.rs`, `recovery/input.rs`, `replay.rs`, `replay/{input,items,projection,values}.rs` and `replay/values/cmp.rs`; no other file in the crate is missing docs.

## Decisions

Each item gets a doc comment describing what it is or does and, where a parameter or marker selects behavior, what it selects. `#![deny(missing_docs)]` goes at the top of `protocol/src/lib.rs` for the same reason as in `relay` and `cli`: a crate inheriting `[lints] workspace = true` cannot add crate-specific `[lints.rust]` overrides.

## Risks / Trade-offs

- Future public items in `protocol` must carry docs.
- `missing_docs` checks presence, not accuracy; review compares each doc with its implementation.
