# Proposal

## Why

ETHOS 0.3.0-beta.1 was published on 2026-12-26 at 00:12:51 UTC as a pre-release, tagged
`v0.3.0-beta.1` (annotated tag `c2788643`, peeling to `c007b0881`), with the release declaration
`ethos-0.3.0-beta.1.mise.toml`. The owner's rule R-68 asks every governed repository to move its
pin to each new ETHOS release at once. The same release carries the shared rule of Change
`measures-serve-their-outcome` (the design rule on derived measures and protected outcomes).
This repository pins ETHOS 0.2.0 and its Rust dependency lock holds packages that are behind.

## What Changes

- Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.2.0 to 0.3.0-beta.1 and
  regenerate `.config/mise/mise.lock` with native `mise lock` for the declared platforms.
- Move the Rust crates that are behind in `rust/Cargo.lock` to the latest stable releases with
  `cargo update`: cc 1.16.0, thiserror 2.0.24 and thiserror-impl 2.0.24, and the remaining crates
  `cargo update` reports.
- Carry the new shared design rule on derived measures and protected outcomes in
  `openspec/config.yaml`; it arrived on dev with `json-codec-option` (b2e21e3), which applied
  `ethos lane repair-paradigm --apply`, and this Change inherits it on its refreshed base.
- Rebind the repository runtime to 0.3.0-beta.1 through `ethos hook install`.
- Record the move under `Unreleased` in `CHANGELOG.md`.

**BREAKING**: none. No wire text, command or behaviour changes.

Out of scope: the rust-version floor and the workflow actions, which are current or supplied by
the ETHOS model; the publication to the forge and the Lane's retirement, which follow landing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None (`skip_specs`). The Change moves a pin and locked crates, it changes no behaviour the specs
state.

## Impact

The toolchain pin, its lock, the Cargo lock and the changelog move.
