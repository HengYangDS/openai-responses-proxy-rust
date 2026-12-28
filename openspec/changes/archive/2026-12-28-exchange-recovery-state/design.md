# Design

## Context

`responses.rs` builds `exchange_value`, logs admission, then calls `exchange::open_upstream(exchange_value.clone(), transport)`. `open_upstream` owns its `Exchange` parameter and loops over attempts: `exchange_upstream`, then `http_error` or `transport_error` on failure. Those handlers mutate the exchange (provider-bound degradation swaps in the sanitized body and sets `used_provider_bound_degradation`; input-variant dialogue sets `used_input_variant_dialogue`; capacity recovery sets `used_capacity_recovery`; accepted counters are recorded). Because the caller passed a clone, all of that is lost when `open_upstream` returns. `relay_responses_json(&exchange_value, ...)` then reads stale flags, and `relay_sse(&mut exchange_value, ...)` rebuilds its `RelayContext` from stale flags and body.

## Goals / Non-Goals

**Goals:**

- Recovery state from `open_upstream` reaches the downstream relay and stream paths.
- A regression test fails on the clone and passes on the fix.

**Non-Goals:**

- Changing any recovery decision, retry ceiling, payload, log line, counter name or HTTP status.
- Refactoring `open_upstream` or `Exchange` beyond the signature.

**Survey.** No new module or capability is created; the fix edits the existing `open_upstream` signature and its single caller. `tool-survey` was run and showed no installed tool covering an in-repo Rust state-passing fix.

## Decisions

**`open_upstream(exchange: &mut Exchange, ...)`.** The function is the only place that mutates recovery state before the response is relayed, and it has one caller. Taking `&mut Exchange` keeps one owner of the state and removes the clone. Inside, `exchange_upstream(exchange, None, None)`, `http_error(exchange, ...)`, `transport_error(exchange, ...)`, `accepted_recovery(exchange)`, `transport_exhausted(exchange, ...)` and `downstream::deadline_exceeded(exchange, ...)` already take references, so only the call sites change from `&exchange`/`&mut exchange` to `exchange`.

**Regression test.** A listener integration test with a mock upstream that returns 400 `invalid_encrypted_content` for a body containing `encrypted_content` and 200 for the sanitized body, then reads `/healthz` and asserts `provider_bound_content_recovery_attempts` and `provider_bound_content_recovery_accepted` are both 1. A relay-level test would need a transport stub; the listener harness already exists and covers the real path.

## Risks / Trade-offs

- The listener test depends on the mock upstream matching the exact classification (`error.type == invalid_request_error`, `error.code == invalid_encrypted_content`); if classification changes the test must be updated with it.
- Passing `&mut` through `open_upstream` is a small API change; the single caller is updated in the same commit.
