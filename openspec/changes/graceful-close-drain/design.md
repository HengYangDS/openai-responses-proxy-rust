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

`drain_unread(stream)` reads and discards bytes into a 16 KiB buffer until EOF, an error, or a 100 ms deadline from entry, setting the read timeout to the remaining time before each read and stopping when no time remains. `ConnectionIo::close_gracefully(&mut self)` flushes the write stream, calls `shutdown(Shutdown::Write)` and calls `drain_unread` on the read half. `Handler::handle_connection` calls it once after its request loop, and `reject_connection` uses the same bounded drain after its 503 response.

## Risks / Trade-offs

- A closing connection waits up to 100 ms for the client to finish sending. The response is already flushed and the write side half-closed, so the client can read it immediately.
