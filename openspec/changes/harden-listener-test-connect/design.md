# Design

## Context

`request_raw` in `cli.rs` calls `TcpStream::connect(("127.0.0.1", port)).unwrap()`. Under parallel workspace tests, macOS can return `EADDRNOTAVAIL` for a loopback connect even though the listener is running; the proof run then fails a test that is unrelated to the change under proof.

## Goals / Non-Goals

**Goals:**

- Retry transient loopback connect failures for a bounded time so a healthy listener is reached.

**Non-Goals:**

- Changing the listener or relay code.
- Hiding a listener that fails to start; `wait_for_health` still fails after its deadline.

## Decisions

- Add `connect_loopback(port)` that retries `TcpStream::connect` every 20 ms for up to 10 seconds and then panics with the last error; `request_raw` uses it.
- Split the listener tests and their helpers into `tests/listener.rs`; the pre-commit code-size gate limits one file to 500 lines.

## Risks / Trade-offs

A genuinely down listener still fails the test after 10 seconds; the delay applies only when connect keeps failing.
