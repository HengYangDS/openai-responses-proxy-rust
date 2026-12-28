# Proposal

## Why

`open_upstream` takes its `Exchange` by value, and `responses.rs` passes `exchange_value.clone()`. Every recovery mutation made while opening the upstream response — `used_provider_bound_degradation`, `used_input_variant_dialogue`, `used_capacity_recovery`, the rewritten `attempt_body` and the recovery metrics — is written to the clone and dropped when `open_upstream` returns. The caller then relays with the stale original: `downstream::relay_responses_json` calls `input_variant_accepted` and `provider_bound_accepted` on the stale state, so the accepted counters and log lines for a recovery that actually succeeded are never recorded, and `relay_sse` re-derives its degradation decision from the stale flags and body. A 0.3.0 loopback smoke test showed `provider_bound_content_recovery_attempts=1` with `provider_bound_content_recovery_accepted=0` after a successful degraded retry.

## What Changes

- Change `open_upstream` to take `exchange: &mut Exchange` and mutate the caller's exchange in place.
- Pass `&mut exchange_value` from `responses.rs`.
- Add a regression test that drives one provider-bound degradation retry through the relay and asserts the accepted counter increments once and the flag persists.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal state-passing bug fix with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/exchange_retry.rs`, `rust/crates/relay/src/relay/responses.rs`, and the relay or listener tests.
- No wire behaviour, payload, retry ceiling, log line or HTTP status changes.
