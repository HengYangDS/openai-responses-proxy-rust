# Design

## Context

`clock::monotonic()` is the only process clock for relay deadlines, implemented over a `OnceLock<Instant>`. `upstream_client::open_request` uses the hyper client to talk to a loopback or remote origin and stores the response body in a thread-local map keyed by id; `upstream::read_chunk` and `read_body` read that body, and `sse::read_one_stream` parses SSE events from it. Relay unit tests currently build no real socket and never cross a deadline.

## Goals / Non-Goals

**Goals:**

- Make deadline expiry testable without real waiting, without changing production time reads.
- Drive the real client, chunk reader and SSE reader against bytes that arrive one at a time over TCP.

**Non-Goals:**

- Changing the clock in production or in `upstream_client`'s timer call; the tokio timeout still uses real time, so tests either return before it or advance the frozen clock past the deadline.
- Covering TLS, remote origins or the exchange retry state machine; retry/degradation logic already has its decision tests.

**Survey.** The workspace already uses thread-local state in `upstream_client` and a settings lock in relay tests. No test-only framework or dependency is added.

## Decisions

`clock.rs` gains a `#[cfg(test)]` thread-local `Option<f64>`. `monotonic()` returns that value when set; otherwise the existing `OnceLock<Instant>` value. A `FrozenClock` guard returned by `clock::freeze(start)` sets the value and restores `None` on drop, and exposes `advance(seconds)`. Tests that read the clock through `relay::relay::tests` run on one thread, so the override needs no global lock.

The test harness binds `TcpListener` on `127.0.0.1:0` and spawns a thread that accepts one connection, reads the request head and `Content-Length` bytes, then writes each script piece with a flush and a short pause so hyper delivers them as separate reads; it closes the socket at the end. A response without `Content-Length` and with `Connection: close` ends at EOF, which lets the harness avoid chunked framing.

Tests drive `upstream_client::open_request` against the harness, then `upstream::read_body` or `sse::read_one_stream` with a minimal recording `DownstreamTransport`. The deadline test freezes the clock before the first read, advances it past the exchange deadline through the guard, and asserts the next `upstream::read_chunk` returns `upstream::EXCHANGE_DEADLINE`.

## Risks / Trade-offs

- The test clock is compiled out of release builds; no production path changes.
- A one-byte script still relies on the kernel or hyper coalescing; tests assert the reassembled result rather than the number of reads, so they hold whether bytes arrive singly or merged.
- The harness holds a socket open; each test joins its server thread before asserting.
