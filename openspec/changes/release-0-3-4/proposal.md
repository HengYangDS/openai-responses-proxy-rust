# Proposal

## Why

`v0.3.3` is the latest published release (2026-12-30). Since then the accepted `dev` and `main` heads carry two accepted Changes: `consolidate-dialogue-recovery` (`c351697`), which makes `input::build_recovery` the single dialogue recovery implementation used by `recover_dialogue` and keeps the envelope of a literal `$dict` projected body; and `harden-log-path-guard` (`35583d0`), which writes the operational log file only when the runtime configuration supplies an absolute `PROXY_LOG` path. `VERSION` and the Cargo workspace still read `0.3.3`, so these changes cannot ship as a signed patch release.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.4`, and refresh the workspace package versions in `Cargo.lock`.
- Record the changes under a `0.3.4` changelog entry dated 2026-12-30 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.4` packages.
- Tag the accepted head `v0.3.4` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior beyond the shipped changes and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.4` tag, and the GitHub release assets.
