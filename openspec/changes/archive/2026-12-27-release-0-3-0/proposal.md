# Proposal

## Why

`v0.2.0` is the latest published release (2026-12-25). Since then `dev` carries the five architecture-review changes and the fixes and cleanups listed under Unreleased: a typed Exchange state that also repairs the dormant provider-bound degradation path, direct downstream transport, one owner for the wire error payloads, a pure retry/recovery decision, workspace lints, typed product errors, product-native error wording, and the ETHOS 0.3.0-beta.2 pin. The version files still read `0.2.0`, so a signed `v0.3.0` release cannot be tagged from the current head.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.0`, and refresh the workspace package versions in `Cargo.lock`.
- Record the changes landed since the last changelog update under Unreleased, move all Unreleased entries under `0.3.0` dated 2026-12-28, and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.0` packages.
- Tag the accepted head `v0.3.0` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.0` tag, and the GitHub release assets.
