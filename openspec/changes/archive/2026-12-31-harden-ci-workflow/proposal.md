# Proposal

## Why

The repository has no dependency update configuration, so Cargo dependencies receive no automated update pull requests. Committee P1 supply-chain and CI hardening.

## What Changes

- Add `.github/dependabot.yml` with a weekly Cargo update entry for `rust/` targeting the `dev` accepted branch.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- New `.github/dependabot.yml`.
