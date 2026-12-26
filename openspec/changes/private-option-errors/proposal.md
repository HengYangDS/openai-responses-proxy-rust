# Proposal

## Why

Three private helpers still return `Result<_, ()>`: `relay::operational_log::urlsplit_path`, `relay::admission::url_hostname` and `serving::digest::{encode_canonical_object, encode_canonical}`. They reject invalid input with no payload, so every caller converts the error to `Option` or a product error by hand. After `json-codec-option` these are the last unit-error results in the workspace.

## What Changes

- Return `Option<String>` from `urlsplit_path` and `url_hostname`, and `Option<()>` from `encode_canonical_object` and `encode_canonical`; replace `Err(())` and `ok_or(())?` with `None` and `?`.
- Update the callers: `safe_request_path` uses `let Some(path) = ... else`, `is_local_client` drops `.ok().flatten()`, and `canonical_json` maps `None` to the same `PayloadDigestError` message.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal cleanup with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/operational_log.rs`, `rust/crates/relay/src/relay/admission.rs`, `rust/crates/serving/src/serving/digest.rs`, and this OpenSpec Change.
