# Design

## Context

`admit_response` and `release_response` update a static counter; both tests assert absolute deltas from a snapshot taken at their start.

## Goals / Non-Goals

**Goals:**

- Make the two tests independent of execution order and parallelism.

**Non-Goals:**

- Changing admission code or the counter semantics.

**Survey.** No production module changes.

## Decisions

Add `static TEST_LOCK: Mutex<()>` in the test module and lock it in both test bodies.

## Risks / Trade-offs

- The lock only serialises the two current tests; a future test that calls `admit_response` must also take `TEST_LOCK`.
