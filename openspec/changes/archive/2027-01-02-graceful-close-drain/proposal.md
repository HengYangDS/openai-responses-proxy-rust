# Proposal

## Why

When the server refuses a request before reading its body (an unsupported method, an error, or a route that does not consume the body), the handler drops the socket with unread bytes in the kernel receive queue. Closing a socket with unread data sends a TCP reset, which can discard the error response the client has not read yet. The retrospective recorded this residual RST on route refusal as an open server-side defect.

## What Changes

- Add `ConnectionIo::close_gracefully`: flush, half-close the write side, then drain unread client bytes with a bounded 100 ms deadline before the socket closes.
- Call it at the end of every connection in `Handler::handle_connection`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving/src/serving/transport.rs`, `rust/crates/serving/src/serving/server.rs`, `rust/crates/serving/src/serving/tests.rs`.
- A closing connection can take up to 100 ms longer when the client keeps its write side open after a response.
