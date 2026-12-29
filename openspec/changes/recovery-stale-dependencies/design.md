# Design

## Context

The protocol crate owns request-local compaction and dialogue recovery. Its `Deps::retain` maps dependency edges and required indices from old input positions to the positions of the retained items. `input::build_recovery` returns the updated dependencies in `InputRecovery.dependencies`, and the relay stores them in `recover_input_variant`. The sibling functions `execution::compact_request` and `execution::recover_dialogue` call `deps.retain` on a local copy and return only `(body, metrics)`, so the relay's `exchange.input_dependencies` keeps the original indices after the attempt body was compacted.

## Goals / Non-Goals

**Goals:**

- Every successful protocol recovery returns the dependencies remapped to its returned body, and the relay stores them before the next attempt.
- An out-of-range dependency index produces the existing `INDEX_OUT_OF_RANGE` error instead of a panic.

**Non-Goals:**

- Changing the recovery decisions, budgets, gate order or metrics fields.
- Changing the wire payload of a successful response.

**Survey.** No new module or capability is created; the fix edits existing protocol and relay functions and their tests, so no new tool or implementation file is needed.

## Decisions

**Dependencies in the recovery tuple.** `execution::compact_request` and `execution::recover_dialogue` return `{"$tuple": [body, metrics, dependencies]}`; the third element is the remapped encoded `InputDependencies`. `recover_dialogue` takes it from the `try_build` result, which now returns the retained dependencies alongside the body and metrics. Callers that read the first two elements (`tuple_pair`) are unaffected. `compact_request` already sets `budget_met` for the best smaller candidate; returning dependencies for that path uses the same `deps.retain(&indices)`.

**Relay stores returned dependencies.** After a successful `compact_request` in `recover_response_failed` and `recover_capacity`, and after a successful `recover_dialogue`, the relay reads the third tuple element and assigns it to `exchange.input_dependencies`. `recover_input_variant` already does this for `InputRecovery.dependencies`. The provider-bound degradation projection carries its own `input_dependencies` in the stored `provider_bound_body` tuple, and `apply_provider_bound_degradation` assigns that value alongside the body, so no body replacement relies on index preservation across a projection pass.

**Bounds check in `try_build`.** While building the dialogue, look up each retained index with `input_items.get(index as usize)` and return `errors::labelled(errors::INDEX_OUT_OF_RANGE, "index out of range")` when it is missing, matching `input::build_recovery`. Negative or oversized indices therefore fail closed as an error rather than panicking.

## Risks / Trade-offs

- The recovery tuple gains a third element; the only consumers read it by position through `tuple_pair` or the new third-element read, and the encode/decode in `recovery::compact_request` and `recovery::recover_dialogue` passes the tuple through unchanged.
- A malformed dependency index now returns an error to the caller instead of panicking; the request still fails, but without a handler panic.
- The regression tests cover the protocol tuple dependencies (both the budget-met and smallest-candidate returns) and the bounds error; a listener test exercises the two-stage response-failed path, and the provider-bound assignment is covered by the existing degradation listener test and review.
- Refusal tuples remain `[null, null]` with two elements; the relay reads the third element only from a returned body and metrics pair, which always has three.
