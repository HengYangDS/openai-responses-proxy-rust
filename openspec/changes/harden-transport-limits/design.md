# Design

## Context

`ConnectionIo::read_line` calls `BufReader::read_until(b'\n', line)`, which grows without bound and returns only on a newline, so a client can send an unbounded header line. `TcpStream` read timeouts apply per read syscall, so a byte-per-timeout trickle never expires. In the relay, `upstream_client` keeps opened responses in thread-local `RESPONSES`/`VALUES` maps; `close_quietly` removes them. `exchange_retry::http_error` returns `Err(failure)` on an exchange deadline before closing the error response, and `responses.rs` can return early after opening. `settings::current()` clones `Settings` on every accessor call.

## Goals / Non-Goals

**Goals:**

- Bound memory and time spent parsing HTTP request headers.
- Close every opened upstream response on every exit path by construction.
- Stop cloning `Settings` on every accessor call.

**Non-Goals:**

- Bounding connection count, blocking accept or graceful drain (separate P1 item).
- Changing the thread-per-connection server model.
- Changing the settings environment variables or loading.

**Survey.** Existing `ConnectionIo` and `upstream_io` are extended in place; no new dependency or module.

## Decisions

`transport::read_line_bounded<R: BufRead>(reader, line, limit) -> io::Result<LineRead>` scans `fill_buf` for `\n`, appending at most `limit` bytes (newline included) and returning `LineRead::{Line,Eof,TooLong}`. `ConnectionIo::read_line(line, limit, deadline)` sets the socket read timeout to the remaining header budget before each line and maps `WouldBlock`/`TimedOut` to `LineRead::Timeout` and other errors to `Closed`. `parse_request` gives the request line its own idle budget of `IDLE_KEEPALIVE_TIMEOUT_SECONDS`: a timeout with no bytes read closes silently as before, and a timeout after partial bytes answers 408. Once the request line is read, a fresh budget of the same length bounds the whole header block. It answers 414 for a too-long request line, 431 for a too-long header line or more than 100 headers, and still closes silently on EOF or reset as before.

`upstream::ResponseLease` wraps an opened response `Value`; `Deref<Target = Value>` lets existing readers keep taking `&Value`, and `Drop` calls `close_quietly`. `exchange_upstream` wraps the response immediately after `open_request`, `open_readonly` wraps its result, `http_error_response` returns a lease, and `open_upstream` returns `Option<ResponseLease>`. A non-2xx upstream response arrives as `Err(UPSTREAM_HTTP)` with its id in the message, so the two paths that abandon that error without relaying it — the catalog header deadline in `open_readonly` and the pre-content reconnect error in `relay_stream` — drop `http_error_response(&error)` to close it. `relay_sse` takes `&Value`; `reopened` holds `Option<ResponseLease>`. Explicit `close_quietly` calls remain and are idempotent.

`settings::RelaySettings.settings` becomes `Arc<Settings>`; `current() -> Arc<Settings>` returns `Arc::clone`, and `proxy_log_path` keeps its existing direct read.

## Risks / Trade-offs

- A client that sends headers slower than the 5-second total budget now receives 408 and a closed connection; legitimate loopback clients send headers in one write, so this is not expected to affect real callers.
- 8192-byte lines and 100 headers are generous for this loopback protocol; a caller needing more would get 431 or 414. No current client sends large headers.
- `ResponseLease` closes on drop, so the `http_error_response` value can no longer outlive its scope; all current callers use it within the same function.
- `Arc<Settings>` still takes the mutex per accessor call; the saving is the clone of the whole settings struct, not lock removal.
