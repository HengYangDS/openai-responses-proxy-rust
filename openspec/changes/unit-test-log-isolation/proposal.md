# Proposal

## Why

The relay crate's unit tests call recovery functions such as `apply_provider_bound_degradation`, which write through `operational_log::log`. In a test build `settings::proxy_log_path()` still resolves the default path from the real `HOME`: `~/Library/Logs/openai-responses-proxy-rust/proxy.log` on macOS, `~/.local/state/openai-responses-proxy-rust/proxy.log` on Linux. Each run of the relay crate's unit tests therefore wrote test lines into the user's live service log and echoed them to the test output. On 2026-12-29 the host service log held 23 copies of `req=7 event=provider_bound_content_recovery upstream=http://localhost/v1 omission_markers=1 bytes=123->235 path=/http/localhost/v1/responses` at 07:44 local time and 32 by the independent review at 08:10, one per unit-test run (body length 123 bytes, request id 7 and `localhost` origin come from the test fixture in `relay/src/relay/tests.rs`). A run of that test with `HOME` set to a temporary directory created `Library/Logs/openai-responses-proxy-rust/proxy.log` there.

## What Changes

- Make `operational_log::log` a no-op in unit-test builds (`cfg!(test)`) so unit tests neither append to the configured operational log nor echo log lines to stderr.
- Production builds and integration tests, which run the product binary without `cfg(test)`, keep logging unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a test-isolation fix with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/operational_log.rs` and the OpenSpec change files.
- No wire behaviour, payload, log line, counter or configuration changes in product builds.
