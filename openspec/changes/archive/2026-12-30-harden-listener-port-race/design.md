# Design

## Context

`main.rs` repeats the probe pattern in six tests and ignores `wait_for_health`'s result. `wait_for_health` panics when the child exits early, so a port collision cannot be retried.

## Goals / Non-Goals

**Goals:**

- Make a port collision retry instead of failing the test.
- Remove the unguarded settings read in the relay test.

**Non-Goals:**

- Changing the listener binary or production bind behaviour.
- Fixing the watchdog unit test's synthetic port probe.

**Survey.** No production module changes.

## Decisions

`try_wait_for_health(port, child) -> Result<String, String>` returns the health response on success and an error string when the child exits early or the connect deadline passes. `start_listener_configured(base, configure)` loops five times: bind an ephemeral port, drop the probe, build the fixture, call `configure(&root)`, spawn, and return `(port, root, guard)` on the first healthy start; otherwise it drops the child and retries. `start_listener(base)` passes a no-op closure. The body-limit test keeps its config edit through `configure`. The relay test holds `settings::CONFIGURE_LOCK` for its duration, the same lock the settings test uses.

## Risks / Trade-offs

- A port collision now costs a brief retry (at most five attempts) instead of a failed test; if all five fail the helper panics with the last error.
- `start_listener` returns the guard, so existing `drop(child)` calls keep their meaning.
