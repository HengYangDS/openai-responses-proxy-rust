# Proposal

## Why

`v0.3.5` is the latest published release (2026-12-31). Since then the accepted `dev` head carries the local-client admission fix, which matches HTTP header names case-insensitively so codex CLI and other clients sending lowercase `host` headers are admitted instead of refused with `403 local_client_required`, and listener signal handling that stops and drains on SIGINT and SIGTERM. `VERSION` and the Cargo workspace now read `0.3.6` from the preparation commit, and this change completes the release notes for the shipped head.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.6`, and refresh the workspace package versions in `Cargo.lock`.
- Record the change under a `0.3.6` changelog entry dated 2026-12-31 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.6` packages.
- Tag the release commit that carries the `0.3.6` version bump with `v0.3.6` using the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: code changes beyond the version bump and changing codex or AIGW configuration.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.6` tag, and the GitHub release assets.
