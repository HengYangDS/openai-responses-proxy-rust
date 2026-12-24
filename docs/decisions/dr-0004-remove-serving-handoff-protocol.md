---
subject: openai-responses-proxy-rust:decision-0004-remove-serving-handoff-protocol
role: decision
state: canonical
decision_id: DR-0004
decision_status: accepted
date: 2026-12-25
relations:
  part_of: README.md
  depends_on: dr-0002-native-install-and-upgrade.md
  updates: DR-0002
---

# DR-0004: Remove the Serving Handoff Protocol

## Context

DR-0002 replaced lifecycle handoff with bounded stop/start supervision and kept the protocol-v2 listener handoff inside the serving domain. The product assembles the handoff context with no child-spawn function and rejects an inherited listener, so the `/control/handoff` endpoint always fails with `handoff_prepare_failed`. No lifecycle command calls the endpoint; upgrade and rollback prove the successor through `/healthz` and the process identity check. The handoff modules, route, child role, and control tests therefore add unreachable surface.

## Decision

Remove the serving handoff protocol whole: delete the handoff module tree, the `/control/handoff` route, the handoff binding in the control bindings, the `--internal-handoff-child` role, the handoff child startup branch, and the unused `pending_handoff_wait` helper. Keep the `/healthz` runtime identity fields that the status command and the deployment health proof read: pid, accepting, draining, and the payload manifest digest. Rename the payload identity helper that returns the release and digest fields to `identity_fields`.

## Alternatives Rejected

- **Keep the handoff protocol in the serving domain:** rejected because no product path can start a handoff and the endpoint only returns a refusal.
- **Keep the route with a static refusal:** rejected because no caller uses the endpoint and an unknown path already receives the relay refusal.
- **Remove the runtime identity fields with the handoff module:** rejected because the status command and the deployment health proof compare those fields against the selected generation.

## Consequences and Boundary

The product exposes only the relay routes and the `/healthz` health endpoint. A client that sends a request to `/control/handoff` now receives the relay route refusal, as for any other unknown path. The health response no longer carries handoff protocol version, capability, state, transaction, or active handler fields. Upgrade and rollback behavior is unchanged.

## Evidence and Revisit

The lane proof and the full test suite pass after the removal. Revisit this decision if a future release needs zero-downtime upgrades and reintroduces a handoff mechanism through a new design that does not depend on an inherited listener descriptor.
