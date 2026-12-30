# Design

## Context

`sanitize_responses_body` calls `finite_loads`, which decodes the raw body to `Vec<char>`, parses it into `JVal`, and encodes it into `serde_json::Value`. `JVal` numbers and strings become `Value` nodes of 32 bytes each, so compact arrays of small numbers (for example a `$bytes` marker with byte integers) expand by roughly 16× per copy, and the candidate map clones the top-level object once more. The body limit bounds the input bytes, not the parsed representation.

## Goals / Non-Goals

**Goals:**

- Bound the parsed representation of a request before the `Value` copy is created.
- Keep the default body limit generous for normal JSON (text, tool definitions, base64 images) while reducing the worst-case transient allocation.

**Non-Goals:**

- Replacing `Value` with a domain model that stores bytes natively (`$bytes -> Bytes` is P2).
- Changing the configurable range of `REQUEST_BODY_MAX_BYTES`.
- Estimating memory exactly; the estimate is a conservative sum of node and string sizes.

**Survey.** In-place change to `finite_loads` and one constant; no new dependency.

## Decisions

`estimated_value_bytes(&JVal)` walks the parsed tree with saturating arithmetic: 32 bytes per scalar or container node, 3 bytes per code point for strings and object keys, summed for array elements and object entries. `finite_loads(raw, max_expanded_bytes)` returns `Result<Value, &'static str>`: invalid JSON or non-finite floats keep the old `invalid_json` reason, and an estimate above the limit returns `request_expansion_limit` before `encode_value` runs. `sanitize_responses_body` passes `MAX_EXPANDED_REQUEST_BYTES` (64 MiB). Tests call `finite_loads` with a small limit directly.

`DEFAULT_REQUEST_BODY_MAX_BYTES` becomes 16 MiB: a 16 MiB pathological array still costs about 256 MiB while parsing `JVal` and at most 64 MiB of estimated `Value`, and ordinary requests with large text or one base64 image fit. Operators can raise it up to the unchanged 256 MiB ceiling when needed.

## Risks / Trade-offs

- A request whose parsed body legitimately exceeds the 64 MiB estimate is now rejected with `request_expansion_limit`; the stated reason names the cause, and a very large base64 payload or input list could hit it near the new 16 MiB default.
- The estimate checks the tree only after `parse_json` has built `JVal`; a pathological body still allocates the `JVal` tree (bounded by the 16 MiB default) before rejection. A parser-level budget is left for the P2 domain-model work.
- Lowering the default changes behavior for callers that relied on sending bodies between 16 MiB and 64 MiB without setting the environment variable.
