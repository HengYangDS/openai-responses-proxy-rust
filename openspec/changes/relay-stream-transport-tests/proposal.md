# Proposal

## Why

The relay crate has five unit tests, none of which exercise a real upstream socket or a deadline. `sse::read_one_stream`, `upstream_client::read_chunk` and `upstream::read_body` handle fragmented HTTP bodies, reconnects and deadline expiry, and `clock::monotonic()` reads the wall clock directly, so deadline behaviour can only be tested by sleeping. Committee P1: relay streaming/exchange tests with a scripted byte-split mock and an injectable clock.

## What Changes

- Add a test-only clock override in `relay/src/relay/clock.rs`: `monotonic()` returns a frozen value while a test guard holds it, and tests can advance it without sleeping.
- Add a scripted TCP upstream harness in the relay tests that answers one request and writes a prepared byte script piece by piece, optionally splitting the response one byte at a time.
- Add tests over that harness: an SSE stream split into single bytes is reassembled and relayed to a recording transport; an HTTP body split into single bytes is read whole; a body read after the frozen clock passes the deadline returns the exchange-deadline error without waiting.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/clock.rs`, `rust/crates/relay/src/relay/tests.rs`.
