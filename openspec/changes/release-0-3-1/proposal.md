# Proposal

## Why

`v0.3.0` is the latest published release (2026-12-28). A 0.3.0 loopback smoke test showed that a provider-bound degradation retry succeeds but `/healthz` reports `provider_bound_content_recovery_attempts=1` with `provider_bound_content_recovery_accepted=0`: `open_upstream` took its `Exchange` by value while `responses.rs` passed a clone, so every recovery flag and the sanitized `attempt_body` were dropped. The same loss also left the SSE path recording no accepted recovery. `dev` and `main` now carry the fix (`exchange-recovery-state`, commits `b91aab9` and `8136a18`), but `VERSION` and the Cargo workspace still read `0.3.0`, so the fix cannot ship as a signed patch release.

## What Changes

- Set `VERSION` and the Cargo workspace version to `0.3.1`, and refresh the workspace package versions in `Cargo.lock`.
- Record the fix under a `0.3.1` changelog entry dated 2026-12-28 and keep an empty Unreleased section.
- Update the distribution page to name the `v0.3.1` packages.
- Tag the accepted head `v0.3.1` with the repository signing key, build and sign the `macos-arm64` and `linux-x86_64` packages, and upload them to the GitHub release.

Out of scope: changing product behavior beyond the shipped fix and adding features.

## Capabilities

### New Capabilities

None; `skip_specs: true` records the release version bump.

### Modified Capabilities

None.

## Impact

- `VERSION`, `rust/Cargo.toml`, `rust/Cargo.lock`, `CHANGELOG.md`, `docs/architecture/distribution.md`, the signed `v0.3.1` tag, and the GitHub release assets.
