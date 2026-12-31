# Design

## Context

`mock_upstream` in the CLI listener tests polls a non-blocking `TcpListener` and accepts connections in a loop. The accepted `TcpStream` is read with `BufReader::read_line`, and an error is folded into 0 and treated like EOF. On macOS an accepted socket may inherit the listener's non-blocking flag, so a request whose bytes have not yet arrived makes `read_line` return `WouldBlock`; the mock then skips the connection and the proxy reports `upstream_outcome_unknown`.

## Goals / Non-Goals

**Goals:**

- Remove the race where the mock closes an accepted connection before reading its request.

**Non-Goals:**

- Changing any production code or the listener test scenarios.

**Survey.** One-line fix in an existing test helper; no dependency or new capability.

## Decisions

After accept, call `stream.set_nonblocking(false)` before setting the read timeout, so the accepted connection blocks for request bytes. The listener itself stays non-blocking so the accept loop can poll the stop flag.

## Risks / Trade-offs

- A stalled client could now block the mock thread up to the existing 60-second read timeout; the tests do not create such clients and the read timeout bounds it.
