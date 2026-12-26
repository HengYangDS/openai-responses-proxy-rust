# Design

## Context

`responses_exchange::build_exchange` assembles the `Exchange` attribute map from `handler`, `method`, `request_id`, `body`, `target`, `headers`, `input_dependencies` and `prompt_cache_key_removed`. Clippy flags the eight parameters; the function carries the workspace's only remaining `#[expect(clippy::too_many_arguments, ...)]`. There is exactly one caller, `relay::responses::relay`, which builds all eight values locally before the call.

## Goals / Non-Goals

**Goals:**

- Remove the lint suppression by making the request shape a named struct rather than an anonymous parameter list.
- Keep the produced `Exchange` JSON byte-identical: same attributes, same insertion order, same values.
- Make the call site read by field name so the dependency value and `prompt_cache_key_removed` flag are self-describing.

**Non-Goals:**

- Changing `Exchange` attributes, defaults or downstream behavior.
- Reusing the struct outside the relay crate or exposing it as public API.

## Decisions

**Struct shape.** Add `pub(super) struct ExchangeRequest<'a>` next to `build_exchange` with fields `handler: &'a Value`, `method: &'a str`, `request_id: i64`, `body: Vec<u8>`, `target: &'a addressing::Target`, `headers: &'a Value`, `input_dependencies: Value` and `prompt_cache_key_removed: bool`. `build_exchange(request: ExchangeRequest<'_>) -> Value` destructures it and inserts the same attributes in the same order.

**Caller.** In `responses.rs`, construct `ExchangeRequest { handler, method, request_id, body, target: &target, headers: &headers, input_dependencies: projection.input_dependencies.clone(), prompt_cache_key_removed: projection.prompt_cache_key_removed }` and pass it to `build_exchange`. The caller remains the semantic owner of the request values; the struct is a transport shape only.

## Risks / Trade-offs

- The struct is visible only inside the `relay` module tree (`pub(super)`); no public signature changes.
- Field order in the struct does not affect JSON output because the attribute map insertion order stays explicit in `build_exchange`.
