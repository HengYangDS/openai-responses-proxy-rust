# Design

## Context

`Handler::handle_connection` loops `handle_one_request` until it returns false, then drops `ConnectionIo`, closing both socket clones. `send_error` writes a `Connection: close` response without consuming the request body. Linux and macOS answer a close with unread receive bytes by sending RST, which can make the client lose the response. `reject_connection` already half-closes and drains, but normal handlers do not.

## Goals / Non-Goals

**Goals:**

- Close every handled connection by flushing, half-closing the write side and draining unread client bytes under a bounded deadline.
- Keep the extra time bounded at 100 ms when the client does not close its write side.

**Non-Goals:**

- Draining during keep-alive; only the final close path changes.

## Decisions

`ConnectionIo::close_gracefully(&mut self)` flushes the write stream, calls `shutdown(Shutdown::Write)`, then reads from the read half into a 512-byte buffer until EOF, an error, or a 100 ms deadline from entry, setting the read timeout to the remaining time before each read. `Handler::handle_connection` calls it once after its request loop. The existing `reject_connection` path keeps its own drain.

## Risks / Trade-offs

- A closing connection waits up to 100 ms for the client to finish sending. The response is already flushed and the write side half-closed, so the client can read it immediately.
