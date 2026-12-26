# Proposal

## Why

Two removable lint suppressions remain in the workspace where the code can simply be simpler. `protocol::recovery::execution::Sanitized` carries `reason` and `prompt_cache_key_removed`, which no caller reads, so they exist only to satisfy a ported shape and are silenced with `#[expect(dead_code)]`. `lifecycle::native::adapter` uses `#[allow(unreachable_code)]` to keep a fallback block that only compiles for unsupported targets.

## What Changes

- Remove `reason` and `prompt_cache_key_removed` from `Sanitized` and the parameters that only fed them; `sanitize` keeps returning `body` and `input_dependencies`.
- Select the native service adapter with per-target `#[cfg]` functions and gate `UnsupportedAdapter` to targets other than macOS and Linux, dropping `#[allow(unreachable_code)]`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal cleanup with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/recovery/execution.rs`, `rust/crates/lifecycle/src/lifecycle/native.rs`, and this OpenSpec Change.
