# Proposal

## Why

`v0.1.0` is the only published release. Since then `dev` carries the native installation and lifecycle feature, the bounded upgrade supervision, and the cleanup and fixes listed under Unreleased. The version files still read `0.1.0`, so a signed `v0.2.0` release cannot be tagged from the current head.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.2.0`, and refresh the workspace package versions in `Cargo.lock`.
- Move the Unreleased changelog entries under `0.2.0` dated 2026-12-25 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.2.0` packages.
- Tag the accepted head `v0.2.0` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.2.0` tag, and the GitHub release assets.
