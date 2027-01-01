# Proposal

## Why

The release ships a `macos-arm64` binary and the mise lock covers macOS, but host CI runs only on `ubuntu-latest`. macOS-specific failures reach the accepted branch unchecked; committee P1 lists a CI macOS runner.

## What Changes

- Add `macos-latest` beside `ubuntu-latest` in `.config/ci/parameters.toml` `[github] runners` and regenerate `.github/workflows/ci.yml`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `.config/ci/parameters.toml`, `.github/workflows/ci.yml`.
- Each push to `dev`, `main` or `proposal/**`, `v*` tag, pull request to `dev`/`main`, and manual dispatch runs the verification job on Linux and macOS; macOS job duration is unmeasured until the first run.
