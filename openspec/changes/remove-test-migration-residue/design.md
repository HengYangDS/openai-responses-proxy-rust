# Design

## Context

The listener test checks that an unrouted path answers `404` with `upstream_route_invalid`. The chosen path string was `/rust-anything-missing`, a name left from the migration tool. The assertion only needs a path that is not a product route. Separately, `.gitattributes` marks files under `rust/openai-responses-proxy-rs/`, `rust/protocol-rs/`, `rust/replay-rs/`, `rust/recovery-rs/`, and `rust/runtime-rs/` as generated, but those directories do not exist in the workspace.

## Goals / Non-Goals

**Goals:**

- Replace the migration-tool name with a product-neutral path while keeping the same assertion.

**Non-Goals:**

- Changing the listener's route handling or the test's other checks.
- Renaming historical records that mention the migration tool.

## Decisions

**Path.** Use `/unknown-route`, which no product route matches, so the `404` assertion stays meaningful.

**Attributes.** Delete the stale generated-file entries and their comments, keeping `* text=auto eol=lf` as the repository's only attribute rule.

## Risks / Trade-offs

- The test only asserts status and error code for that path; the new path has the same shape (one leading segment) and does not touch product code.
