# Design

## Context

The relay owns bounded retry, degradation and streaming for Responses traffic. The audit at `b0e8097` found six localized defects across `downstream.rs`, `sse.rs`, `relay_stream.rs` and `upstream_client.rs`. Each is a branch or state update that disagrees with the adjacent path handling the same condition.

## Goals / Non-Goals

**Goals:**

- Every failed catalog body ends the downstream chunked response in a way the HTTP client can detect (connection close), never leaving a half-written chunked body on a reusable connection.
- A held-event buffer overflow in the main SSE loop produces the same `buffer_limit` result and 503 payload as the end-of-stream path.
- After a provider-bound degradation, later reconnects no longer hold error events.
- A degraded-retry HTTP error whose body cannot be read produces the same 504/502 response as the normal HTTP path.
- `upstream_client::close` releases both thread-local maps for the response id.
- JSON `incomplete` responses are not counted as completed and record a failure.

**Non-Goals:**

- Changing retry counts, backoff, classification, payload shapes on success, or the decision state machine.
- Adding new healthz counters.

**Survey.** No new module or capability is created; the fixes edit existing relay branches. `tool-survey` was run and showed no installed tool covering these in-repo Rust fixes.

## Decisions

**Catalog body termination.** When `relay_readonly_body` has sent chunked headers and cannot finish the body (overflow, incomplete read, deadline or read error), it calls `transport.set_close()` before logging, so the server closes the connection instead of reusing it. The normal clean end still writes the terminating chunk.

**SSE buffer limit helper.** Add `StreamState::buffer_limit(error)` setting `terminal_event = None`, `upstream_detail = "buffer_limit"`, `failure_code = "stream_buffer_limit"` and `upstream_error = Some(error)`; use it for the popped-event limit, the held-event limit from `process_event` in the main loop (setting `limit_hit` so the outer loop breaks), and the end-of-stream path.

**Hold flag from current state.** Compute `relay.degrade_enabled && reopen_enabled` at each `read_stream` call and at the `defer` decision instead of caching it before the loop; `relay.degrade_enabled` is already cleared after any degradation action.

**Degraded HTTP error body failure.** Extract a small helper that records `upstream_error_body_unreadable`, sends the existing 502 `error_payload`, writes the exchange log event and logs the operational event; call `downstream::deadline_exceeded` for a deadline failure and the helper for other failures or a missing response. `exchange_retry::http_error` also closes the upstream error response on its unreadable-body path so the response value is released there too.

**Response value map cleanup.** `upstream_client::close` removes the id from `VALUES` as well as `RESPONSES`; `http_error_response` is read before any close on the error path, so no caller loses its value.

**JSON incomplete counter.** Match the SSE terminal accounting: `status == "completed"` records `responses_completed`; any other validated status records `record_failure("response_incomplete")` and does not increment `responses_completed`.

## Risks / Trade-offs

- Closing the connection after a truncated catalog body makes clients see an incomplete response instead of a silently truncated JSON body; this is the intended error signal.
- The SSE buffer-limit change returns the existing 503 payload where previously the connection closed; only the JSON incomplete counter has a new regression test, and the other fixes are covered by the existing suite and review.
- Removing `VALUES` entries relies on every response being closed; the existing close paths cover success, error and deadline branches, and the error path reads `http_error_response` before closing.
