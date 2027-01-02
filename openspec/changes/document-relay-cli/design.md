# Design

## Context

`cargo check` with `RUSTFLAGS="-W missing_docs"` reports 578 undocumented public items across six crates. This change covers the two smallest public surfaces: `relay` (12 items: the `DownstreamTransport` trait and its 11 methods) and `cli` (45 items: command entry points, options, outcomes and rendering helpers).

## Goals / Non-Goals

**Goals:**

- Document every public item in `relay` and `cli` and deny future undocumented public items in those crates.
- Keep documentation accurate to each item's behavior.

**Non-Goals:**

- Documenting `runtime`, `protocol`, `serving`, and `lifecycle` (follow-up changes) or narrowing public modules.
- Changing any behavior, type or output.

## Survey

`cargo check --workspace` with `RUSTFLAGS="-W missing_docs"` lists 12 items in `relay/src/relay/transport.rs` and 45 across `cli/src/cli.rs` and its submodules. Both crate roots already have module docs.

## Decisions

Each item gets a one- or two-sentence doc comment stating what it does and, for parameters with product meaning, what they select. `#![deny(missing_docs)]` is added at the top of each crate root: a crate that inherits `[lints] workspace = true` cannot add crate-specific `[lints.rust]` overrides (Cargo refuses with `cannot override workspace.lints in lints`), so a crate-level attribute is the direct place for this crate-only gate. The lint is checked with the workspace clippy and test runs.

## Risks / Trade-offs

- Denying `missing_docs` in these two crates requires future public items there to carry docs; internal helpers stay private and unaffected.
- The remaining four crates stay undocumented until their follow-up changes; the workspace lint is enabled only when all six are covered.
