# Proposal

## Why

Three private helpers still return `Result<T, ()>`: `relay::operational_log::urlsplit_path` and `serving::digest::{encode_canonical_object, encode_canonical}`. They reject invalid input with no payload, so every caller converts the error to `Option` or a product error by hand. After `json-codec-option` these are the last unit-error results in the workspace.

## What Changes

- Return `Option<String>` from `urlsplit_path` and `Option<()>` from `encode_canonical_object` and `encode_canonical`; replace `Err(())` and `ok_or(())?` with `None` and `?`.
- Update the two callers: `safe_request_path` uses `let Some(path) = ... else`, and `canonical_json` maps `None` to the same `PayloadDigestError` message.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal cleanup with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/operational_log.rs`, `rust/crates/serving/src/serving/digest.rs`, and this OpenSpec Change.
