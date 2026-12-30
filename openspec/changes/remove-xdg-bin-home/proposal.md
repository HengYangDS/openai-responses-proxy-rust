# Proposal

## Why

`lifecycle::command::path` takes an `environment` value and reads `XDG_BIN_HOME` (with `is_true` and `expand_user` helpers and unit tests for absolute and relative values), but its only caller, `InstallationContext::create` in `context.rs`, passes an empty JSON object. The branch is therefore unreachable, the documented link location is always `~/.local/bin/openai-responses-proxy-rust`, and documentation never mentions `XDG_BIN_HOME`. The owner asked to delete it.

## What Changes

- Reduce `command::path` to the fixed `$HOME/.local/bin/<command>` path and remove the `environment` parameter, the `XDG_BIN_HOME` parsing, and the `is_true` and `expand_user` helpers.
- Update the single caller in `context.rs`.
- Replace the `XDG_BIN_HOME` unit test with a plain path test.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a small cleanup with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/lifecycle/src/lifecycle/command.rs` and `rust/crates/lifecycle/src/lifecycle/context.rs`.
- No installed layout or user-visible behaviour changes: the command link stays at `~/.local/bin/openai-responses-proxy-rust`.
