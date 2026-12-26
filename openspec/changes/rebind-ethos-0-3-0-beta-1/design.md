# Design

## Context

`.config/mise/config.toml` pins `github:HengYangDS/ethos` 0.2.0, locked for linux-x64 and
macos-arm64. `rust/Cargo.lock` holds the workspace's crate versions; `openspec/config.yaml` holds
the artifact rules.

## Goals / Non-Goals

**Goals:**

- The ETHOS pin names 0.3.0-beta.1 and the lock holds its archives for the declared platforms with
  provenance.
- `rust/Cargo.lock` names the latest stable releases of the crates that are behind.
- `openspec/config.yaml` carries the new shared design rule on derived measures.

**Non-Goals:**

- Changing a command, wire text or behaviour.
- Moving the rust-version floor or the workflow actions.

## Decisions

### 1. One Change for the pin, the shared rule and the crate moves

R-68 moves the pin at once; the crate moves and the shared rule join the same repository Change so
this repository sees one landing.

### 2. The shared rule arrives through the base

The new shared design rule on derived measures and protected outcomes is already in
`openspec/config.yaml` on dev from `json-codec-option` (b2e21e3), which applied
`ethos lane repair-paradigm --apply`. This Change inherits it on its refreshed base and edits no
rule.

## Risks / Trade-offs

- A new crate version can change a dependency's behaviour the suite relies on -> the Change lands
  only after the check, readiness and the full proof pass on the lane head. If a move adds a gap,
  the pin move lands first and the crate moves split into their own Change.
