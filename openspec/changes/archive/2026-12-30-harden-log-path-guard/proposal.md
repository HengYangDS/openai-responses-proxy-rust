# Proposal

## Why

`relay::operational_log::log` skips writing with `cfg!(test)`, which is true only when the relay crate is compiled as its own unit-test binary. A test in any other crate that links the relay library gets a non-test build, so an error path that calls `log` resolves the log path from the default state directory (the real user's `~/Library/Logs/openai-responses-proxy-rust/proxy.log`) and writes there.

## What Changes

- Keep relay settings unconfigured until `configure` is called, and treat the proxy log path as enabled only when `configure` received an absolute `PROXY_LOG` path (the same rule the runtime configuration applies). Production always passes `PROXY_LOG` from the runtime configuration (`runtime_spec::environment`), so its logging is unchanged.
- Remove the `cfg!(test)` guard from `operational_log::log`; the path boundary now decides whether a log file exists. Unconfigured or path-less settings make `log` return without touching the file.
- Add a relay unit test proving that a call with no injected log path writes nothing (no file and no append counter change), and that an explicit injected path in a temporary directory is written; serialise it with the settings unit test through a test-only lock.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal test-isolation hardening with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/settings.rs` and `rust/crates/relay/src/relay/operational_log.rs`.
- Production listener behaviour is unchanged because `runtime_spec::environment` always includes `PROXY_LOG`. A process that never calls `configure` no longer writes a log file.
