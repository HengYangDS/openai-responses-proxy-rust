# Design

## Context

`ConnectionIo::write` applies `self.timeout` to the socket, but the SSE relay path never sets it; only catalog and read-only paths call `arm_write_timeout`. `admission` increments and decrements plain counters at call sites.

## Goals / Non-Goals

**Goals:**

- Bound every downstream SSE write (headers, held prelude, event frames) by the remaining exchange deadline.
- Release admission counts on every exit path via `Drop`.

**Non-Goals:**

- Changing the exchange deadline value, retry policy or transport trait shape.
- Bounding connection count or graceful drain (separate change).

**Survey.** No new module or capability is created; the change adds one helper in `downstream.rs`, one field in `StreamState`, and two guard types in `admission.rs`.

## Decisions

**Deadline-bounded write.** `with_write_deadline(transport, deadline, write)` reads the previous timeout, arms `min(previous, remaining)` with the existing `arm_write_timeout` (which returns `EXCHANGE_DEADLINE` when no time remains), runs the closure, and restores the previous timeout. On a write error the restore is best-effort so the original error wins; on success a failed restore is returned. `sse::StreamState` stores the deadline resolved in `read_one_stream`; `emit` wraps `on_first_write` and the prelude/frame writes in one call so headers are covered.

**RAII admission.** `HandlerGuard` and `ResponseGuard` hold an `Option<i64>` active count. `ResponseGuard::active()` exposes the count for the admitted log line and `release()` consumes it, logs the new count, and marks it released; `Drop` releases any remaining guard. `server.rs` holds `HandlerGuard` for the duration of `handle_one_request` and drops the manual `handler_counted` flag and `Drop` impl. `relay.rs` re-exports the guard type from `begin_handler`.

## Risks / Trade-offs

- A slow but legitimate client that cannot accept a frame within the remaining exchange deadline now gets the stream cut at the deadline, which is the documented exchange deadline semantics. The write timeout is capped by any previously configured timeout, so it never widens a tighter timeout.
