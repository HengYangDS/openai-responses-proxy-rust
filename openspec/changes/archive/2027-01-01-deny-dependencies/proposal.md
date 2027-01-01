# Proposal

## Why

The Rust workspace has no dependency policy gate: advisories, license conflicts, duplicate versions, wildcard requirements and non-crates.io sources are checked only by CI compilation. Committee P1 calls for a `cargo-deny` CI step.

## What Changes

- Add `rust/deny.toml` beside the workspace manifest with advisory, license, ban and source rules for the two supported targets (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`). The rules cover runtime and build dependencies; cargo-deny 0.22 excludes dev-dependencies from its graph.
- Pin `cargo-deny 0.22.3` in `.config/mise/config.toml` and regenerate `.config/mise/mise.lock`.
- Add `mise exec --locked -- cargo deny --manifest-path rust/Cargo.toml --config rust/deny.toml check` to the GitHub supply checks in `.config/ci/parameters.toml` and regenerate `.github/workflows/ci.yml`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- New `rust/deny.toml`; `.config/mise/config.toml`, `.config/mise/mise.lock`, `.config/ci/parameters.toml`, `.github/workflows/ci.yml`.
- `mise install --locked` installs one additional prebuilt tool (`cargo-deny`) on the two locked platforms; the CI job gains one supply step that fetches the RustSec advisory database and checks the locked workspace's runtime and build dependencies. Dev-dependencies such as `proptest` are outside this gate.
