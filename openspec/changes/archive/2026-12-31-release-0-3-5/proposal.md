# Proposal

## Why

`v0.3.4` is the latest published release (2026-12-30). Since then the accepted `dev` and `main` heads carry the committee P0/P1 program: bounded write deadlines and RAII admission guards, release packaging hardening, observability and CLI contract fixes, deterministic listener tests, request transport limits with leased upstream responses, server connection bounds with blocking accept and drain, batched SSE writes, a request JSON expansion guard with a 16 MiB default body limit, and crate privacy with `unreachable_pub` denied. `VERSION` and the Cargo workspace still read `0.3.4`.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.5`, and refresh the workspace package versions in `Cargo.lock`.
- Record the changes under a `0.3.5` changelog entry dated 2026-12-31 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.5` packages.
- Tag the release commit that carries the `0.3.5` version bump with `v0.3.5` using the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: new features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.5` tag, and the GitHub release assets.
