# Proposal

## Why

The retry and recovery decision for one upstream attempt is spread through `http_error` and `transport_error` in `exchange_retry.rs` as a chain of `if` statements inside functions that also log, sleep, send payloads and mutate the exchange. The ordering (provider-bound degradation, capacity recovery, input-variant recovery, response-failed compaction and dialogue, transient backoff, exhaustion) cannot be tested without a transport, settings and the runtime, so the relay tests only cover small helpers. This is architecture review candidate 5.

## What Changes

- Add `exchange_decision.rs` with the pure types `DecisionState`, `Declined`, `AttemptOutcome`, `Disposition` and `Action`, and the pure function `decide(&DecisionState, AttemptOutcome) -> Action`.
- Rewrite `http_error` and `transport_error` so each builds the state and outcome, calls `decide`, and executes the returned action; when a recovery attempt declines, the executor records the decline and calls `decide` again. Recovery mutations, logs, telemetry, cooldowns, pauses and payloads stay in the executors in the same order.
- Add unit tests in `exchange_decision.rs` pinning the HTTP and transport ladders, the attempt-budget boundaries, decline fall-throughs and the action order.
- Keep every recovery choice, retry ceiling, backoff, payload, log line, telemetry event and HTTP status unchanged.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal decision-seam extraction with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay.rs`, `rust/crates/relay/src/relay/exchange_decision.rs` (new), `rust/crates/relay/src/relay/exchange_retry.rs`, and this OpenSpec Change.
