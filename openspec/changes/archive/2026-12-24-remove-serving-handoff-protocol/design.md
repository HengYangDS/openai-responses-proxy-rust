# Design

## Context

DR-0002 chose bounded stop/start supervision for upgrades and left the protocol-v2 handoff inside the serving domain. The listener still serves `POST /control/handoff`, but `entrypoint::handoff_context` sets `spawn_process: None` and rejects `Listener::Inherited`, so preparing a handoff fails before a child starts. No lifecycle command calls the endpoint; `deployment` proves the successor through `/healthz` and `pid_matches`.

`handoff::runtime_identity` supplied `pid`, `accepting`, `draining`, `payload_manifest_sha256`, and the handoff-only fields to `/healthz`; the relay status supplies `release`, `serving_payload_sha256`, and `release_receipt_sha256`. `status` and the deployment health proof compare all of these except the handoff-only fields. Removing the handoff module must keep the fields those readers compare.

## Goals / Non-Goals

**Goals:**

- Remove the unreachable handoff protocol, its route, its child role, and its unused CLI helper.
- Keep the `/healthz` identity fields that `status` and the deployment health proof read.

**Non-Goals:**

- Changing stop/start upgrade, rollback, or supervision.
- Changing the payload identity format or the `release` and digest fields.

## Decisions

- Replace `handoff::runtime_identity` with `entrypoint::runtime_identity` returning `pid`, `accepting`, `draining`, and `payload_manifest_sha256`. Drop the handoff-only fields `handoff_protocol_version`, `handoff_capabilities`, `handoff_transaction_id`, `handoff_state`, and `active_handlers`.
- Remove `pending_handoff_wait` from the CLI: nothing calls it.
- Delete the handoff files rather than keeping a stub route; an unknown `/control/handoff` request now reaches the relay route as an invalid upstream path, like any other unknown path.

## Risks / Trade-offs

A client that probes `/control/handoff` now gets the relay refusal instead of the handoff refusal; no product caller exists, and the client-route guide states the endpoint belongs to the lifecycle controller, which no longer has one.
