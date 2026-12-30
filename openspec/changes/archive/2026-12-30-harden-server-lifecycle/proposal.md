# Proposal

## Why

Committee P1 reliability: the serving loop polls a non-blocking listener every 5 ms while idle, spawns one unbounded thread per accepted connection, and `server_close` only sets a flag with no way to wake the accept loop or wait for in-flight connections. An idle process burns wakeups, and a burst of loopback clients can create unbounded threads.

## What Changes

- Switch the listener to blocking `accept`; `server_close` wakes it with one loopback connect to the listener address.
- Bound concurrently served connections at `MAX_CONNECTIONS` (128): new connections beyond the bound receive `503 Service Unavailable` with `Connection: close` and are closed.
- Track active connection slots with an RAII guard; connections stop taking new keep-alive requests once stop is set, and `serve_forever` waits up to 10 seconds for active connections to finish after the accept loop exits.
- Coalesce the listener test harness's request head and body into one socket write so a server that answers before reading an ignored body cannot reset the connection while the client is still writing the body.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving/src/serving/server.rs`, `rust/crates/serving/src/serving/tests.rs` and `rust/crates/cli/tests/listener/support.rs`.
