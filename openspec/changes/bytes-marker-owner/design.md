# Design

## Context

Encoded values represent a byte string as the marker object `{"$bytes": [b0, b1, ...]}`. Product code creates it in `protocol::validate_json_response`, `protocol::recovery::json::bytes_value` and tests; `relay::downstream::decode_bytes`, `relay::exchange::decode_bytes` and `lifecycle::runtime_spec::path_from_value` decode it. The two relay decoders disagree: `downstream` accepts any map with a `$bytes` array and drops or truncates elements, `exchange` requires a single key but still casts values past 255 to `u8`.

## Goals / Non-Goals

**Goals:**

- One owner in the shared `runtime::json_value` module for encoding and decoding the `$bytes` marker.
- Decoding accepts exactly the marker shape and byte range (integers 0..=255), refusing malformed markers.

**Non-Goals:**

- Replacing `serde_json::Value` with a full domain `Value` enum or `$tuple` type (later change; the extension point is this module).
- Changing `$bytes` truthiness, iteration or equality in `relay::encoded`, `relay::telemetry` and `protocol::replay::values`, or the `recovery::diagnostic` repr renderer.

## Survey

`rg '$bytes'` over `rust/crates` finds constructors in `protocol` (2) and decoders in `relay` (2) and `lifecycle` (1), plus marker tables, comparisons that treat `$bytes` as an array of numbers, and the `recovery::diagnostic` repr renderer, which formats elements with `\x{b:02x}` rather than decoding bytes; those are untouched.

## Decisions

`bytes_value(data: &[u8]) -> Value` builds the marker with the byte values as JSON numbers. `bytes_from_value(value: &Value) -> Option<Vec<u8>>` returns `Some` only when the value is an object with exactly one key `$bytes` whose value is an array of integers in 0..=255; non-arrays, extra keys, non-integers and out-of-range numbers return `None`. The relay `downstream` decoder keeps its `unwrap_or_default` fallback for a missing tuple body; `exchange` keeps its error class and message. `runtime_spec::path_from_value` refuses a malformed byte path with its existing install error.

## Risks / Trade-offs

- Strict decoding rejects input the old relay decoders tolerated (extra keys, out-of-range or non-integer elements); these inputs were already malformed markers, and no product encoder produces them.
- The helper works on `serde_json::Value`; a native domain `Value` with a `Bytes` variant remains the later step.
