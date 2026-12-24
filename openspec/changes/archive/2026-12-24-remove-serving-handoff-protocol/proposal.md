# Proposal

## Why

The serving domain still carries the protocol-v2 listener handoff that DR-0002 replaced with bounded stop/start supervision. The product assembles the handoff context with `spawn_process: None`, so `POST /control/handoff` always fails with `handoff_prepare_failed`, and no product path calls the endpoint. The child role, the session state, the transition graph, and the control route add surface without behavior.

## What Changes

- Delete `rust/crates/serving/src/serving/handoff/` and its module declaration.
- Remove the `/control/handoff` route, the handoff binding in `control::Bindings`, and the `handoff_child` entry path.
- Remove the `--internal-handoff-child` role and the unused `pending_handoff_wait` presentation helper.
- Replace `handoff::runtime_identity` with a runtime identity function that reports the health fields the lifecycle already reads: pid, accepting, draining, and the payload manifest digest.
- Rename `LoadedPayloadIdentity::handoff` to `identity_fields` because its fields are now the runtime identity fields, not a handoff exchange.
- Update the client-route guide, add DR-0004, and record the change in the changelog.

Out of scope: the stop/start lifecycle behavior, the payload identity format, and historical decision records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records dead-code removal.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving`, `rust/crates/cli`, `rust/crates/lifecycle` identity callers, `docs/guides/client-route.md`, `docs/decisions/`, `CHANGELOG.md`, and this OpenSpec Change.
