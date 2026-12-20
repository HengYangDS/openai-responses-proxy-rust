# Proposal

## Why

The owner wants `openai-responses-proxy` rewritten completely in Rust while keeping the product's public behavior. Every later port unit needs a workspace that builds, a single executable that carries the product identity, and quality gates that ETHOS can run, so this change creates that base before any unit is ported.

## What Changes

- Add a Cargo workspace under the product directory `rust/` whose crates follow the product's dependency direction: `runtime`, `protocol`, `relay`, `serving`, `lifecycle`, and the `cli` binary crate `openai-responses-proxy`.
- Carry the product identity constants into the Rust workspace and expose the public command names through the binary's `--version` and `--help` front door.
- Declare the ETHOS proof gates `rust-format`, `rust-lint`, and `rust-test` in `.ethos/profile.toml` and record the Rust toolchain floor in the workspace manifest.
- Commit `rust/Cargo.lock` and ignore Cargo build output.

## Capabilities

### New Capabilities

- `rust-workspace`: The Rust workspace build, the product executable identity, and the quality gates that prove formatting, lint, and tests.

### Modified Capabilities

## Impact

- Affects the repository root, `.ethos/profile.toml`, and `README.md`, and adds `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/crates/`, and `.gitignore`.
- The Python source repository stays untouched as the behavioral reference; no Python code is copied into this repository.
- Adds the Rust toolchain and Cargo to the development environment; the ETHOS proof gates replace the Python quality gates of the source repository.
