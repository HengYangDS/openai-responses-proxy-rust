# Proposal

## Why

Lifecycle admission and the CLI lifecycle commands have failure-path tests only: `artifact::admit` is tested with a missing signature or a foreign platform, and the CLI tests cover `status --json` on an empty home and `install` with missing paths. A signed archive that should be admitted and the CLI's success responses on an empty home are untested.

## What Changes

- Add an `artifact::admit` test that builds a valid archive and platform manifest, signs the checksum manifest with a fresh Ed25519 key through `ssh-keygen`, authorizes the key in the trust anchor, and checks the admitted artifact's version, platform, files and digests. A signature from an unauthorized key must be refused.
- Add CLI tests for `doctor --json` (fails with `ok: false`) and `uninstall --json` on an empty isolated home.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/lifecycle/src/lifecycle/artifact/tests.rs`, `rust/crates/cli/tests/native_cli.rs`.
