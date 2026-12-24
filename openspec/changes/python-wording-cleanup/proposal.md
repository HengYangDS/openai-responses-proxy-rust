# Proposal

## Why

The product is an independent Rust executable, but 58 Rust source comments and several current documents still explain behavior by reference to the earlier Python implementation. Those references make the code read like a port and obscure the actual encoding and error rules.

## What Changes

- Rewrite the Rust source comments that mention Python so they state the tagged-value encoding, type names, numeric formatting, JSON parsing, and error rules directly.
- Rewrite the current product documents (`README.md`, `CHANGELOG.md`, `docs/decisions/dr-0001`, `openspec/specs/rust-product/spec.md`, `.gitignore`) to describe the product without referring to the Python implementation as a reference frame.

Out of scope: behavior changes, archived OpenSpec Changes, and `reference/` (a local untracked directory).

## Capabilities

### New Capabilities

None; `skip_specs: true` records a wording-only change.

### Modified Capabilities

None.

## Impact

- `rust/crates/**/src/**/*.rs` comments, `README.md`, `CHANGELOG.md`, `docs/decisions/dr-0001-product-identity-and-release.md`, `openspec/specs/rust-product/spec.md`, `.gitignore`, and this OpenSpec Change.
