# Proposal

## Why

The declared Proof gates compile, lint and test the workspace but never build rustdoc. Broken intra-doc links or rustdoc warnings can land unnoticed; committee P1 lists a `cargo doc` gate.

## What Changes

- Add a `rust-doc` static Proof gate to `.ethos/profile.toml` running `cargo doc --manifest-path rust/Cargo.toml --workspace --no-deps --locked --offline --config 'build.rustdocflags=["-D", "warnings"]'`, and adds it to `code_correctness_gates` so the default and full Proof run it.
- List the `rust-doc` gate in `docs/governance/release-and-change.md`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `.ethos/profile.toml`, `README.md`, `docs/governance/release-and-change.md`.
- ETHOS Proof runs one additional offline gate (about 8 seconds on this host) and fails on any rustdoc warning in the six workspace crates.
