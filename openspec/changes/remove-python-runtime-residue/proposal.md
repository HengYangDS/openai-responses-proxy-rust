# Proposal

## Why

The standalone Rust product still sends `Python-urllib/3.14` as its upstream `User-Agent` and removes `PYTHON*`, `PYINSTALLER_*`, and `_PYI_*` variables from child environments (and sets `PYINSTALLER_RESET_ENVIRONMENT`). These are residue from the earlier runtime and do not describe this product.

## What Changes

- Send `openai-responses-proxy-rust/<version>` as the default upstream `User-Agent`.
- Remove the `PYTHON*`, `PYINSTALLER_*`, and `_PYI_*` environment filters and the `PYINSTALLER_RESET_ENVIRONMENT` entry from native child environments; keep the product-prefix filter.

Out of scope: other environment sanitization, the wire contract for request projection, and archived OpenSpec Changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an identity cleanup with no spec delta.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/{upstream_handlers.rs,upstream_client.rs}`, `rust/crates/serving/src/serving/handoff/protocol/process.rs`, `rust/crates/lifecycle/src/lifecycle/candidate.rs`, and this OpenSpec Change.
