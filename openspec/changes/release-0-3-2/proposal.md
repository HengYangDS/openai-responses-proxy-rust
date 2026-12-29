# Proposal

## Why

`v0.3.1` is the latest published release (2026-12-28). Since then the accepted `dev` and `main` heads (`5c2fbd1`) carry six relay recovery and streaming fixes from `relay-recovery-defects`: catalog connections close on truncated chunked bodies, held-event buffer limits in the SSE main loop return the shared 503 result, the degradation hold flag is recomputed per read, degraded-retry HTTP error body failures return 504/502, `upstream_client::close` releases the response value, and JSON `incomplete` responses are not counted completed. `VERSION` and the Cargo workspace still read `0.3.1`, so these fixes cannot ship as a signed patch release.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.2`, and refresh the workspace package versions in `Cargo.lock`.
- Record the fixes under a `0.3.2` changelog entry dated 2026-12-29 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.2` packages.
- Tag the accepted head `v0.3.2` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior beyond the shipped fixes and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.2` tag, and the GitHub release assets.
