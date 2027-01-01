# Proposal

## Why

The Proof gates in `.ethos/profile.toml` declare `network_policy = "offline"`, but the hosted workflow only runs `mise install --locked --jobs=1` before `ethos prove --host`; the Rust dependencies are still fetched by the first gate that compiles. The supply phase does not declare crate acquisition.

## What Changes

- Add `mise exec --locked -- cargo fetch --locked --manifest-path rust/Cargo.toml` to `supply.checks.github` in `.config/ci/parameters.toml` and regenerate the CI projection, which also moves the model-pinned `mise-action` from v5.3.0 (`924e7c58`) to v5.7.0 (`c722c743`).

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `.config/ci/parameters.toml`, regenerated `.github/workflows/ci.yml`.
