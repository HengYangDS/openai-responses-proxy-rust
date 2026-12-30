# Proposal

## Why

Committee P1 performance: the SSE relay writes each event separately (`with_write_deadline` plus one `write_handler` and a fresh chunk-frame allocation per event), copies each raw event out of the receive buffer, and clones the whole event payload and its `response` object for every event, even though most events are small deltas.

## What Changes

- Accumulate chunk-frame output in the stream's pending buffer and flush it once per upstream read chunk (or at a held-event release) under one write deadline, still calling `on_first_write` before the first write.
- Borrow the raw event from the receive buffer while projecting it, clearing the buffer afterwards instead of copying each event first.
- Pass the raw event and the small protocol helpers by reference in the protocol crate (`sse_event_data(&[u8])`, `stream_error_code(&Value)`, `failure_diagnostic(&Value)`, `event_type_label(&Value)`), and borrow the `response` object from the payload instead of cloning it.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/sse.rs`, `rust/crates/protocol/src/protocol.rs`.
