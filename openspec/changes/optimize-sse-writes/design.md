# Design

## Context

`StreamState::emit` handles one event at a time: a held event appends a chunk frame to `prelude`, and any other event runs `with_write_deadline`, calls `on_first_write` if needed, writes the prelude, then writes a freshly allocated frame. `read_one_stream` already reads up to 8192 bytes per upstream chunk and splits it into events, so a chunk of many small events causes many socket writes. `pop_event` copies each event into a new `Vec` before draining the buffer, and `process_event` clones the parsed payload for `stream_error_code` and clones the nested `response` object on every event that has one.

## Goals / Non-Goals

**Goals:**

- One downstream write (and one write-deadline window) per upstream chunk of events instead of one per event.
- No per-event copy of the raw event bytes or the `response` object.

**Non-Goals:**

- Changing event validation, hold/release rules, buffering limits or retry behaviour.
- Changing the chunk framing of the downstream body or the `on_first_write` timing relative to the first emitted bytes.
- Adding compression or vectored writes to the transport trait.

**Survey.** In-place changes to `sse.rs` and the protocol helpers; no new dependency.

## Decisions

`StreamState` keeps `prelude` as the pending output buffer for both held frames and released frames. `emit` appends the chunk frame to `prelude`; when the stream has not written yet and no released frame is pending it applies the existing `sse_buffer_max_bytes` budget to the raw event bytes as before, otherwise it marks `pending_release` and records the raw bytes of the first released event for `on_first_write` (one copy per stream; the only caller ignores the bytes). `flush` takes the pending buffer and first-event bytes, and when `pending_release` is set runs one `with_write_deadline`: `on_first_write(response, first)` if not yet written, then one `write_handler` of the whole pending buffer.

`read_one_stream` flushes after processing each upstream chunk (including its terminal event or clean-end leftover) and before returning a projection error after a released event. On a buffer-limit failure with nothing released yet the pending held bytes are dropped, matching the current behaviour where held events are never written; when released events precede the failure they are flushed first. `pop_event` returns the event boundary and the caller projects `&buffer[..boundary]` before draining.

Protocol helpers take references: `sse_event_data(&[u8])` reads the borrowed event lines; `stream_error_code(&Value)`, `failure_diagnostic(&Value)` and `event_type_label(&Value)` use `as_dict`/`string_points` on the borrow. `process_event` borrows `response` from the payload and only builds the small `{"error": ...}` wrapper for the nested error code, so a `response.completed` payload with its full output is no longer cloned.

## Risks / Trade-offs

- Events from one upstream chunk reach the client together instead of one write each; latency per event becomes the chunk read time, which is already how the bytes arrive from upstream. A held stream still writes nothing until release, as before.
- If a write fails mid-batch, the whole pending buffer is lost from the transport's perspective, same as a failed single-event write; the stream stops with the write error.
- Spending one `with_write_deadline` per chunk instead of per event reduces timeout arming; any single write still gets the same remaining budget.
