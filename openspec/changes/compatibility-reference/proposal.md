# Proposal

## Why

The product transforms every request before forwarding and has defined recovery paths for upstream failures, but the documentation only summarizes this in one sentence. A user or operator deciding whether a provider is compatible needs the concrete projection rules and failure behaviors the code implements.

## What Changes

- Add `docs/reference/compatibility.md`: the provider-portable projection, tool-call pairing, agent message forwarding, and upstream failure and recovery behaviors with their observable outcomes.
- Link the page from the documentation index and the reference index.
- Declare the page in the layout gate's closed documentation set.
- Record the addition in `CHANGELOG.md`.

Out of scope: product behavior, code changes, and release artifacts.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this documents existing behavior.

### Modified Capabilities

None.

## Impact

- `docs/reference/`, `docs/README.md`, `rust/crates/cli/tests/architecture.rs`, `CHANGELOG.md`, and this OpenSpec Change.
