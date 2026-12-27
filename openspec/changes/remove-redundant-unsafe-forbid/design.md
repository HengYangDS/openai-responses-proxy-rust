# Design

## Context

The workspace manifest sets `unsafe_code = "forbid"` in `[workspace.lints.rust]`, and every crate manifest sets `[lints] workspace = true`. Some module files still carry their own `#![forbid(unsafe_code)]` attributes from an earlier layout. Rust already rejects `unsafe` code in all crates through the workspace lint, so the module attributes add no enforcement.

## Goals / Non-Goals

**Goals:**

- Leave one declaration of the unsafe-code ban: the workspace lint table.

**Non-Goals:**

- Changing the lint level or any crate manifest.
- Changing code behavior.

## Decisions

**Remove the duplicates.** Keep the workspace lint as the single source; delete the seven module attributes.

## Risks / Trade-offs

- If a crate later stops opting into workspace lints, the ban would need a crate-level declaration again; the workspace lint and the architecture test keep that visible.
