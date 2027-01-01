# Proposal

## Why

`docs/reference/configuration.md` lists the environment variables beside the code table in `runtime/src/config/environment.rs`, but nothing checks the two agree. Adding or renaming a key can leave the reference stale.

## What Changes

- Add a test in the runtime configuration tests that extracts every `OPENAI_RESPONSES_PROXY_RUST_*` name from `docs/reference/configuration.md` and asserts the set equals `runtime_environment()`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/config/tests.rs`.
