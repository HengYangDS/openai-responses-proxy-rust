# Proposal

## Why

Two findings from the Rust excellence committee. First, downstream SSE writes never arm a write timeout from the exchange deadline: a client that stops reading blocks the connection thread and the upstream stream indefinitely (`ConnectionIo::write` uses the stored timeout, which streaming never sets). Second, admission counters use manual `begin_handler`/`end_handler` and `admit_response`/`release_response` pairs; an early return leaks the active count.

## What Changes

- Add `downstream::with_write_deadline`, which arms the transport timeout from the remaining exchange deadline (bounded by the previous timeout), runs the write, and restores the previous timeout.
- Carry the stream deadline in `sse::StreamState` and wrap the first-write callback, prelude and event chunk writes in `with_write_deadline`.
- Bound the terminal `0\r\n\r\n` chunk, relayed error responses (`relay_error`) and deadline-bearing JSON payloads (`send_payload_with_deadline`) by the exchange deadline; the post-deadline 504 uses a fresh catalog-timeout write budget so the error can still be delivered.
- Make admission counts RAII: `begin_handler` returns a `HandlerGuard` whose `Drop` decrements, and `admit_response` returns a `ResponseGuard` with `active()` and `release()`, releasing on drop if not released. Update `server.rs` and `responses.rs`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a reliability hardening with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/{downstream,sse,admission,responses,relay}.rs` and `rust/crates/serving/src/serving/server.rs`.
- A stalled downstream client now fails the stream with the existing `DOWNSTREAM_DEADLINE` error at the exchange deadline instead of pinning the thread forever; no normal-path response changes.
