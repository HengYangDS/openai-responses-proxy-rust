# Design

## Context

`protocol::recovery::execution::sanitize(raw)` parses a Responses request body, sets `store` to `false`, removes the provider bindings `previous_response_id`, `conversation` and `prompt_cache_key`, trims `reasoning.encrypted_content` from `include`, projects `input`, and returns a `Sanitized` with `body: Option<Vec<u8>>` and `input_dependencies`. `compact_request` and `recover_dialogue` call it internally; no test calls it directly.

## Goals / Non-Goals

**Goals:**

- Pin the successful projection result: `store` is `false`, provider bindings are absent, `reasoning.encrypted_content` is gone from `include` while another entry stays, and a `function_call`/`function_call_output` pair produces the dependency edge `[1, 0]`.
- Pin every refusal branch to `body: None` with empty dependencies: malformed JSON, non-object JSON, `include` not a string array, empty-string `input`, non-array `input`, missing `input`, and an `input` projection rejection.

**Non-Goals:**

- Changing sanitize behavior, error text or recovery policy.
- Testing every projection rule; those belong to the replay tests.

## Decisions

**Test location.** Add two tests to the existing `#[cfg(test)] mod tests` in `rust/crates/protocol/src/recovery.rs`; a sibling test module can reach `super::execution::sanitize` because `execution` is a private child module of `recovery`.

**Assertions.** For the valid request, decode the returned body with `serde_json::from_slice` and assert the specific keys: `store == false`, no provider-binding keys, `include` keeps only the non-encrypted entry, and the message input is retained. A separate tool-call pair asserts the non-empty dependency edge. For refusals, use a table of raw bodies and assert `body.is_none()` and `input_dependencies` equals the empty-dependency shape.

## Risks / Trade-offs

- The tests assert behavior already implemented; a failure means a real regression in sanitize or the projection rules.
- Using the public `compact_request`/`recover_dialogue` path would not distinguish refusal reasons; calling `execution::sanitize` directly tests the shared boundary.
