# Design

## Context

`ResilientProxyServer::build` sets the listener non-blocking; `serve_forever` accepts or sleeps 5 ms in a loop, spawns a thread per connection with no count, and `server_close` stores a stop flag that nothing wakes. The server is bound to loopback by configuration, but a local client can still open connections faster than requests complete.

## Goals / Non-Goals

**Goals:**

- No busy-polling while idle.
- A hard bound on concurrently served connections with a clear refusal.
- A stop path that stops accepting, stops keep-alive reuse, and waits for in-flight connections.

**Non-Goals:**

- A worker pool or async runtime; the thread-per-connection model stays.
- Signal handling: `entrypoint::run` still stops only when the process is signalled by the OS.
- Making connection limits configurable through the environment.

**Survey.** Uses only `std::net`, `std::sync` and existing `ConnectionIo`; no new dependency or module. A wake-up connect to the listener is the standard std-only way to interrupt a blocking `accept`.

## Decisions

`build` leaves the listener blocking. `server_close` stores `stop` and makes one `TcpStream::connect_timeout` to the listener's local address (mapping an unspecified bind address to loopback) so a blocked `accept` returns; `serve_forever` breaks when `stop` is set and then calls `drain`.

`active: Mutex<usize>` plus `drained: Condvar` counts connections. `acquire_slot` returns a `ConnectionSlot` holding an `Arc` of the server and fails when the count is already `MAX_CONNECTIONS`; `ConnectionSlot::drop` decrements and notifies when the count reaches zero. `start_connection` acquires the slot before spawning, and the slot moves into the thread closure, so a failed spawn also releases it. When no slot is available the server writes a fixed `503` response with `Connection: close` and drops the stream.

`drain` waits on `drained` until the count is zero or `DRAIN_TIMEOUT_SECONDS` (10) elapse. `Handler::handle_connection` checks `stop` before each keep-alive request, so an idle keep-alive connection finishes after its current request or its 5-second idle read timeout.

## Risks / Trade-offs

- A connection at the limit gets a bare 503 without `Server`/`Date` headers; loopback clients only see this under a burst above 128 concurrent connections.
- `drain` gives up after 10 seconds and `serve_forever` returns while a slow request thread could still run; the process normally exits right after, and production has no in-process stop caller yet.
- The wake-up connect consumes one accept without a request; the loop checks `stop` before serving it and drops it.
- The 128 limit is a constant, not configuration; a legitimate workload needing more concurrent connections would require a code change.
