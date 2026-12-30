# Design

## Context

`execution::try_build` and `input::build_recovery` both produce the compacted current-turn request from the same rules. `recover_dialogue` and `compact_request` call `execution`, while the relay's `recover_input_variant` and `recovery::build_recovery` call `input`. The implementations agree on the main path but duplicate the logic.

## Goals / Non-Goals

**Goals:**

- One owner for dialogue recovery logic: `input::build_recovery`.
- Both public entry points return the same recovery for the same request.

**Non-Goals:**

- Unifying `execution::sanitize` and `replay::sanitize_responses_body` (both feed the shared implementation and are not part of the duplicate recovery logic).
- Changing request formats, metrics keys, budgets or error codes.

**Survey.** No new capability or module is created; the change deletes one duplicate function and adds tests in an existing module.

## Decisions

**Delegation.** `execution::build_recovery` calls `super::input::build_recovery` with the same arguments and maps `InputRecovery` to `(Vec<u8>, RecoveryMetrics, Value)`: both metrics structs carry the same five fields, so the mapping is a field-by-field conversion. Refusal returns `Ok(None)`. `try_build` is removed.

**Refusal and malformed dependencies.** Both implementations call `deps.required()` before producing a body, so malformed `InputDependencies` return the same `MissingAttributeError` from both entry points. `execution::build_recovery` returns `Ok(None)` when `input::build_recovery` has no recovery, so both public wrappers keep their `[null, null]` refusal tuples.

**Literal `$dict` bodies.** `input::build_recovery` previously replaced a `DictRef::Pairs` projected body with an empty map, keeping only `input`; old `try_build` cloned the pairs. The shared implementation now converts the pairs to a map with the same key conversion as `replay::projection::sanitize_responses_body`, so a `$dict` body keeps its envelope. The unreachable `Deps::Invalid` arm in the dependencies update is removed.

**Tests.** In `recovery.rs`, add a test that calls `recover_dialogue` and `build_recovery` (the public wrapper over `input::build_recovery`, plus `input::build_recovery` directly for the returned dependencies) with the same request and compares the recovery bytes, metrics and dependencies, and a second test with malformed `InputDependencies` that asserts both return the same error.

## Risks / Trade-offs

- `recover_dialogue` now uses `replay::sanitize_responses_body` and `deps::parse` through `input` instead of `execution::sanitize` and `deps::resolve`. Both handle ordinary JSON bodies identically; they differ only for a body carrying a literal `$dict` marker with a lone-surrogate key, where `sanitize_responses_body` drops the surrogate and `execution::sanitize` preserved the pairs. That input is pathological and the shared behaviour is the one the relay already used for `recover_input_variant`.
