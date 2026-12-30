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

`estimated_value_bytes(&JVal)` lives in `protocol/json.rs` and walks the parsed tree with saturating arithmetic: `size_of::<Value>()` (80 bytes with `preserve_order`) per scalar or container node, per object entry one node plus the UTF-8 byte length of the key, the exact UTF-8 length of ordinary strings, and `size_of::<Value>()` per code point for strings with surrogates, which `encode_value` turns into `$utf16`/`$codepoints` number arrays. `finite_loads(raw, max_expanded_bytes)` returns `Result<Value, &'static str>`: invalid JSON or non-finite floats keep the old `invalid_json` reason, and an estimate above the limit returns `request_expansion_limit` before `encode_value` runs. `sanitize_responses_body` passes `MAX_EXPANDED_REQUEST_BYTES` (64 MiB); `recovery::json::loads` and `loads_finite` apply the same limit so the public recovery entry points cannot bypass it. The relay answers `request_expansion_limit` with status 413, code `request_expansion_rejected` and its own message and telemetry name. Tests call `finite_loads` and `sanitize_responses_body_with_limit` with a small limit directly and check surrogate and object estimates.

`DEFAULT_REQUEST_BODY_MAX_BYTES` becomes 16 MiB: a 16 MiB pathological array costs roughly 450 MiB while parsing `JVal` (`Vec<char>`, `Vec<JVal>` and one `String` per number) before the guard rejects it, and the encoded `Value` is never built. Ordinary requests with large text or one base64 image fit: a 16 MiB ASCII string estimates at about 16 MiB. Operators can raise the body limit up to the unchanged 256 MiB ceiling; the 64 MiB expansion limit stays fixed.

## Risks / Trade-offs

- A request whose parsed body legitimately exceeds the 64 MiB estimate is now rejected with `request_expansion_limit`; the stated reason names the cause, and a very large base64 payload or input list could hit it near the new 16 MiB default.
- The estimate checks the tree only after `parse_json` has built `JVal`; a pathological body still allocates the `JVal` tree (bounded by the 16 MiB default) before rejection. A parser-level budget is left for the P2 domain-model work.
- Lowering the default changes behavior for callers that relied on sending bodies between 16 MiB and 64 MiB without setting the environment variable.
