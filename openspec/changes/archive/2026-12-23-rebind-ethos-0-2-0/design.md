# Design

## Context

The repository pins ETHOS through `.config/mise/config.toml` and `.config/mise/mise.lock`. The
host has ETHOS `0.2.0` installed from the `v0.2.0` GitHub release. The pin and lock currently
describe `0.2.0-beta.18`. This Change only moves the locked tool version and the hook runtime.

## Goals / Non-Goals

**Goals**

- Lock ETHOS `0.2.0` for every declared platform with release-attestation provenance.
- Run the proof and hook runtime on `0.2.0`.

**Non-Goals**

- No product behavior, Rust workspace, dependency, release artifact, or documentation change
  outside the version pin and change record.

## Decisions

### D1. Move the pin and lock with native `mise lock`

Change `"github:HengYangDS/ethos" = "0.2.0"` in `.config/mise/config.toml` and run native
`mise lock`, which resolves the `v0.2.0` release assets for `linux-x64` and `macos-arm64` with
`provenance = "github-attestations"`. Rollback is reverting the pin and lock and running
`ethos hook install` for the previous runtime.

### D2. Converge the hook runtime

After the pin and lock move, run `ethos hook install --runtime` so the repository-family Git-common
hook binding selects installed ETHOS `0.2.0`. Verify the selection with `ethos status --json`.

## Risks / Trade-offs

- [A fresh locked install depends on the published `v0.2.0` release assets] → the lock records
  the published URLs, checksums, and GitHub-attestation provenance; `mise lock --check` verifies
  the locked state.
- [The lane was created under the beta runtime] → the lane's pin, lock, and hook installation are
  completed before the proof, then the new runtime is read back in `ethos status --json`.

## Migration Plan

Revert the pin and lock changes and run `ethos hook install` for the previous installed runtime if
the change must be rolled back.
