# Proposal

## Why

The `relay`, `serving` and `protocol::recovery` module roots expose thin pass-through wrappers whose interface is nearly as complex as the implementation. Most of them have no caller anywhere in the workspace, and several wrap infallible functions in `Result` so callers must handle errors that cannot happen. This follows the architecture review candidate 1 and the earlier removal of unreferenced public items.

## What Changes

- Remove the 29 unreferenced public wrappers from `rust/crates/relay/src/relay.rs`, keeping only the seven entry points serving uses.
- Make the infallible relay entry points return values directly: `snapshot`, `begin_handler`, `end_handler` and `resolver_status` no longer return `Result`; `status` stays fallible and the serving callers are updated.
- Remove the 14 unreferenced top-level wrappers from `rust/crates/serving/src/serving.rs`; lifecycle already uses the submodules directly.
- Remove the unreferenced `recovery::format_diagnostic` wrapper, make `retry_disposition` and `is_exact_validation_error` return values directly, and update their tests and the relay callers.
- Delete the internal relay code that only the removed wrappers reached: the upstream resolver pool and IDNA helpers, `urlopen_direct`, `deadline_opener`, the exception-context log helpers, and the cooldown test-only accessors; the status resolver field reports its static empty state.
- No wire, CLI, or runtime behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal interface cleanup with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay.rs`, the relay modules it reaches (`exchange_retry`, `upstream`, `upstream_handlers`, `upstream_io`, `operational_log`, `cooldown`, `tests`), the removed `upstream_idna` module, `rust/crates/serving/src/serving.rs`, `rust/crates/serving/src/serving/entrypoint.rs`, `rust/crates/serving/src/serving/server.rs`, `rust/crates/protocol/src/recovery.rs`, and this OpenSpec Change.
