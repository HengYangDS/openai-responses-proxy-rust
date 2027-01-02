# Design

## Context

Plain strings and object keys with no surrogates become `serde_json::Value::String` built by `filter_map(...).collect::<String>()`. Rust's `String` growth for a zero lower bound starts at eight bytes and doubles; an empty string allocates nothing. `string_payload_bytes` already charges the parse-time code-point vector and the surrogate wrappers, but charged plain text by its exact UTF-8 length.

## Goals / Non-Goals

**Goals:**

- Charge the `String` capacity for plain strings and keys.
- Keep parser charge and `estimated_value_bytes` equal for duplicate-free input.

**Non-Goals:**

- Modeling `serde_json::Map` tree allocation.

## Decisions

`text_bytes(len)` returns 0 for an empty string and `len.max(8).next_power_of_two()` otherwise, matching the standard `RawVec` minimum non-zero capacity of eight for one-byte elements and doubling growth. `string_payload_bytes` uses it in place of the summed UTF-8 length; keys go through the same function. Empty strings stay at the node cost.

## Risks / Trade-offs

- The estimate rises for plain strings and keys; requests within the added capacity bytes of the budget are rejected earlier with `request_expansion_limit`, while requests well under the budget keep their acceptance.
