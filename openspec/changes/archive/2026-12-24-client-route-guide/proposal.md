# Proposal

## Why

The product installs and supervises a loopback listener, but its documentation never tells a user how to send client traffic through it. The reference product's contract is simple and stable: the client's base URL names the upstream inside the listener path. Without that page a user can install the proxy and still not use it.

## What Changes

- Add `docs/guides/client-route.md`: the base-URL route shape, worked examples, the loopback-only rule for `http` upstreams, port selection, the health endpoint, and the request projection the proxy applies.
- Link the new page from the project README, the documentation index, and the guides index.
- Declare the new page in the layout gate's closed documentation set.
- Record the addition in `CHANGELOG.md`.

Out of scope: product behavior, routing code, release artifacts, and new configuration options.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this adds user documentation for existing behavior.

### Modified Capabilities

None.

## Impact

- `README.md`, `docs/README.md`, `docs/guides/`, `rust/crates/cli/tests/architecture.rs`, `CHANGELOG.md`, and this OpenSpec Change.
