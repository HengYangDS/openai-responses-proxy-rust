# Proposal

## Why

Committee P1 reliability: the serving request parser reads request and header lines with an unbounded `read_until` and per-read 5-second idle timeout, so a loopback client can make the server allocate without limit or trickle headers forever. The relay stores opened upstream responses in thread-local maps keyed by id; several early-return error paths drop the `Value` without calling `close_quietly`, leaking the entry and its `Incoming` body for the rest of the connection thread's life. Every relay settings accessor clones the whole `Settings` under a mutex.

## What Changes

- Bound request-line and header-line length (8192 bytes each), header count (100) and total header-read time (5 seconds) in `serving/server.rs` and `serving/transport.rs`; answer 414, 431 and 408.
- Add `upstream::ResponseLease`, an owned upstream response whose `Drop` calls `close_quietly`; make `exchange_upstream`, `open_readonly`, `http_error_response` and `open_upstream` return it, and borrow it at call sites.
- Store relay settings as `Arc<Settings>` so each accessor clones the pointer rather than the settings.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/serving/src/serving/{server.rs,transport.rs,tests.rs}`.
- `rust/crates/relay/src/relay/{upstream_io.rs,upstream.rs,exchange.rs,exchange_retry.rs,relay_stream.rs,responses.rs,responses_exchange.rs,settings.rs}`.
