# Proposal

## Why

The local-client admission check matches HTTP header names case-sensitively: `is_local_client` looks up `Host` with `encoded::dict_get_opt` and scans `Origin` and `Sec-Fetch-*` with `encoded::contains`, and both compare names byte for byte. codex CLI 0.180.0 sends lowercase header names (`host: 127.0.0.1:8793`), so the installed proxy refused it with `403 local_client_required` (observed 2026-12-31 on generation 867a472834c17ca91028eea7846152e6, port 8793). The same defect lets a browser header spelled in lowercase pass the browser check.

## What Changes

- Match header names in the admission check case-insensitively for the `Host` lookup and the `Origin` and `Sec-Fetch-*` presence check, reusing the relay's existing case-folding header lookup; header values and the loopback host rules are unchanged.
- Add unit tests for lowercase and mixed-case header names on both the admission and the refusal paths.
- State the case-insensitive header-name rule in the `rust-product` specification.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-product`: the local-client admission requirement states that header names are matched case-insensitively.

## Impact

- `rust/crates/relay/src/relay/admission.rs`, `rust/crates/relay/src/relay/upstream_handlers.rs`, `rust/crates/relay/src/relay/upstream.rs`, `openspec/specs/rust-product/spec.md`, and this OpenSpec Change.
