# Design

## Context

`serving::entrypoint::run` creates the server, registers it in the process global for the control endpoints, and calls `serve_forever()`. `ResilientProxyServer::serve_forever` loops on `accept` until `stop` is set, then drains active connections up to `DRAIN_TIMEOUT_SECONDS`. `server_close()` sets `stop` and connects to the listener address to wake the accept loop. Nothing in the process turns SIGTERM or SIGINT into a `server_close()` call.

## Goals / Non-Goals

**Goals:**

- Stop and drain gracefully on SIGTERM and SIGINT.
- Keep the signal thread idle and harmless when no signal arrives.

**Non-Goals:**

- Changing the service supervisor, stop sequence or drain timeout.
- Handling SIGHUP or reloading configuration.

**Survey.** `signal-hook` is the maintained safe Rust crate for installing signal handlers without `unsafe` in our crate (the workspace forbids `unsafe_code`). Its `iterator` feature provides a blocking `Signals` handle; the crate is a dependency of `serving` only.

## Decisions

After `server` is wrapped in `Arc`, `entrypoint::run` creates `signal_hook::iterator::Signals::new([SIGINT, SIGTERM])`, spawns a named thread that waits on `signals.forever().next()` and calls `server.server_close()`, and then calls `serve_forever()`. If signal registration fails the listener still starts without the handler; the failure is not fatal to serving.

The integration test starts a listener fixture, sends SIGTERM through `kill`, waits up to a bounded timeout for the child to exit, and then asserts the exit status is success and a TCP connect to the port is refused.

## Risks / Trade-offs

- On SIGTERM during an active request, the process waits for the drain to finish (bounded by `DRAIN_TIMEOUT_SECONDS`, 10 seconds) instead of exiting at once.
- Signal registration happens on the calling thread before `serve_forever()`; the dedicated thread only waits on the registered signals, and a signal arriving between registration and the thread's first wait stays queued in the signal-hook pipe.
