# Proposal

## Why

A read-only audit of the relay recovery and streaming paths at `b0e8097` found six defects:

1. `relay_readonly_body` (catalog GET) sends chunked headers and then returns after overflow, incomplete upstream read or a read error without writing the terminating chunk or closing the connection, so a reused keep-alive connection carries the next response inside a truncated chunked body.
2. In `read_one_stream`, a `STREAM_BUFFER_LIMIT` error raised while holding pre-content events in the main event loop propagates as a handler exception and closes the connection instead of producing the `buffer_limit` stream result and its 503 payload; only the end-of-stream path converts it.
3. `relay_stream::run` computes `hold_refusal` once before the loop, so after a provider-bound degradation disables further degradation, a later `response.failed` reconnect still holds error events and returns a generic 503 instead of relaying the upstream error.
4. `relay_degraded_http_error` returns `Ok(())` after closing the connection when the degraded retry's HTTP error body cannot be read, leaving the client with no response; the normal HTTP path sends 502 `upstream_error_body_unreadable` or 504 on deadline.
5. `upstream_client::open_request` stores every response in the thread-local `VALUES` map and `close` removes only `RESPONSES`, so a long-lived keep-alive connection leaks one response value per request; `exchange_retry::http_error` also returns on an unreadable error body without closing that response.
6. `relay_responses_json` records `responses_completed` for a validated `incomplete` JSON response, unlike the SSE path which records `streams_incomplete` and a failure.

## What Changes

- Close the downstream connection when catalog chunked relay ends on overflow, incomplete read or read error after headers were sent.
- Convert `STREAM_BUFFER_LIMIT` from held events in the main SSE loop into the same `buffer_limit` result used elsewhere.
- Recompute the hold flag from the current degradation state on every stream read.
- Send the same 504 deadline or 502 unreadable-body response on a degraded-retry HTTP error body read failure.
- Remove the response value from `VALUES` in `upstream_client::close`, and close the upstream error response on the unreadable-body path in `exchange_retry::http_error`.
- Record `responses_completed` for JSON only when `status` is `completed`; record the `response_incomplete` failure otherwise.

## Capabilities

### New Capabilities

None; `skip_specs: true` records targeted defect fixes with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/{downstream,sse,relay_stream,upstream_client}.rs` and relay or listener tests.
- Wire behaviour changes only in the failure cases named above: catalog connections close on truncated bodies, a held-event buffer overflow returns the existing 503 payload, and degraded-retry error-body failures return 504/502 instead of an empty closed connection.
