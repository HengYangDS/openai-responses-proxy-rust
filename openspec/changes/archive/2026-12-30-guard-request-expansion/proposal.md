# Proposal

## Why

Committee P1 memory safety: the request body limit admits 64 MiB of JSON, which the projection parses into a `JVal` tree (code points and nodes) and then encodes into a `serde_json::Value` plus a cloned candidate map. A body of short numbers such as a `$bytes`-style array expands by more than an order of magnitude; 64 MiB of `[1,1,...]` can transiently hold well over a gigabyte and approach three gigabytes of `Value` and `JVal` allocations.

## What Changes

- Estimate the `Value` size of a parsed request before encoding it and reject the request with reason `request_expansion_limit` when the estimate exceeds 64 MiB.
- Lower the default `OPENAI_RESPONSES_PROXY_RUST_REQUEST_BODY_MAX_BYTES` from 64 MiB to 16 MiB; the existing 4 KiB–256 MiB configuration range stays unchanged.
- Answer `request_expansion_limit` with status 413 and code `request_expansion_rejected`, and apply the same expansion limit in the recovery JSON loaders.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/replay/projection.rs`, `rust/crates/protocol/src/recovery/json.rs`, `rust/crates/runtime/src/config.rs`, `rust/crates/lifecycle/src/lifecycle/runtime_spec.rs`, `rust/crates/relay/src/relay/responses.rs`, `rust/crates/cli/tests/listener/support.rs`, `docs/reference/configuration.md`.
