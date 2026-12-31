# Proposal

## Why

Every configuration field's environment key is declared three times: as a one-line `*_env()` accessor in `runtime/src/config.rs`, in the `runtime_environment()` suffix list beside it, and as a field-to-key pair in `lifecycle::runtime_spec::project()`. Adding a field or renaming a key means editing all three, and nothing checks that the three lists agree.

## What Changes

- Replace the 20 `*_env()` accessors and the `runtime_environment()` suffix list with one `ENVIRONMENT_KEYS` table of `(configuration field, environment suffix, value source)` rows and `environment_key(field)` in `runtime/src/config.rs`.
- Derive `runtime_environment()`, the `runtime_spec` schema field list and `runtime_spec::project()` from the table, and move the remaining callers in `lifecycle` and `relay` to `environment_key`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/config.rs`, `rust/crates/lifecycle/src/lifecycle/{runtime_spec,deployment,watchdog}.rs`, `rust/crates/relay/src/relay/{settings,operational_log}.rs`.
