# Design

## Context

`mock_upstream` loops with `!stop && Instant::now() < deadline` where the deadline is 15 seconds, sets a 5-second read timeout on each accepted stream, and the client helper sets a 5-second read timeout; `connect_loopback` and `wait_for_health` use 10-second deadlines. All tests set the stop flag and join the mock thread before asserting, so the deadline was only a leak guard. Under parallel workspace tests a stalled listener or test thread can exceed 5 or 15 seconds, closing the mock connection and producing a 502 that is not about the product.

## Goals / Non-Goals

**Goals:**

- Remove the fixed mock deadline and make the remaining harness timeouts generous enough that load cannot trip them.

**Non-Goals:**

- Changing production timeouts, the relay, or the fake upstream responses.

**Survey.** No new module or capability is created; the change edits timeout constants in one test support file.

## Decisions

**Mock loop.** `mock_upstream` loops until its stop flag is set. Every test that starts it sets the flag and joins the thread; if a test panics earlier, the thread ends with the test process.

**Timeouts.** Replace the mock read timeout, client read timeout, connect deadline and health deadline with a shared `HARNESS_TIMEOUT` of 60 seconds. The per-stream read timeout also bounds a misbehaving connection without being reachable by normal load.

## Risks / Trade-offs

- A genuinely hung listener now fails a test after 60 seconds instead of 5–10 seconds; that is slower but still terminating and avoids false failures.
