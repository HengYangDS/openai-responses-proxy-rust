# Proposal

## Why

`.config/mise/config.toml` pins ETHOS `0.2.0-beta.18`. ETHOS `0.2.0` is now the published stable
release, and the host already has the `0.2.0` Mise installation available. This repository moves
its locked ETHOS release to `0.2.0` so the repository-family hook runtime and proof tooling use the
current stable version.

## What Changes

- Move `github:HengYangDS/ethos` in `.config/mise/config.toml` from `0.2.0-beta.18` to `0.2.0`.
- Regenerate `.config/mise/mise.lock` with native `mise lock` for the declared platforms, keeping
  release-attestation provenance.
- Converge the hook runtime to `0.2.0` with `ethos hook install` and verify it through
  `ethos status --json`.
- Record the pin move under `Unreleased` in `CHANGELOG.md`.

Out of scope: product code, CLI behavior, release artifacts, and unrelated OpenSpec Changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this is a tool-supply and governance rebind only.

### Modified Capabilities

None.

## Impact

- `.config/mise/config.toml` and `.config/mise/mise.lock`.
- The repository-family ETHOS hook runtime binding.
- `CHANGELOG.md` and this OpenSpec Change record.
