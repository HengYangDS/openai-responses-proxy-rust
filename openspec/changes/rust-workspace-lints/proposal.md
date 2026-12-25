# Proposal

## Why

The workspace declares only `unsafe_code = "forbid"` in `[workspace.lints]`, while its Clippy policy lives only in the CI command line (`-D warnings`). Editors, `cargo clippy` without flags and downstream tools therefore see different policies, and the code still carries 42 unnecessary qualifications, 20 elided-lifetime warnings and 17 public types without `Debug`, which `unused_qualifications`, `rust_2018_idioms` and `missing_debug_implementations` catch.

## What Changes

- Declare the Clippy policy in `rust/Cargo.toml` under `[workspace.lints.clippy]` (`all = "deny"`) so every tool applies the same policy without command-line flags.
- Enable `rust_2018_idioms`, `unused_qualifications` and `missing_debug_implementations` in `[workspace.lints.rust]` and fix every resulting warning: remove unnecessary qualification, write explicit `'_` lifetimes, and derive or implement `Debug` for public types.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a lint-policy change with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/Cargo.toml`, the Rust source files that carry the fixed warnings, and this OpenSpec Change.
