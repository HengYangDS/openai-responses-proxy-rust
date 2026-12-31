# Proposal

## Why

The repository has no dependency update configuration, so Cargo and GitHub Actions pins receive no automated update pull requests. Committee P1 supply-chain and CI hardening.

## What Changes

- Add `.github/dependabot.yml` with weekly update entries for the `github-actions` ecosystem at the repository root and the `cargo` ecosystem under `rust/`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- New `.github/dependabot.yml`.
