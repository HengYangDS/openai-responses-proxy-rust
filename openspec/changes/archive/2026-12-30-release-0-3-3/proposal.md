# Proposal

## Why

`v0.3.2` is the latest published release (2026-12-29). Since then the accepted `dev` and `main` heads carry two accepted Changes: `recovery-stale-dependencies` (`23469e4`), which returns remapped `input_dependencies` from the protocol recovery functions, stores them after every relay recovery including provider-bound degradation, and bounds-checks retained indices instead of panicking; and `remove-xdg-bin-home` (`0e31be4`), which deletes the unreachable `XDG_BIN_HOME` command-path branch. `VERSION` and the Cargo workspace still read `0.3.2`, so these changes cannot ship as a signed patch release.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.3`, and refresh the workspace package versions in `Cargo.lock`.
- Record the changes under a `0.3.3` changelog entry dated 2026-12-30 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.3` packages.
- Tag the accepted head `v0.3.3` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior beyond the shipped changes and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.3` tag, and the GitHub release assets.
