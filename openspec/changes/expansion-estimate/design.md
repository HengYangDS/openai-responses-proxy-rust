# Design

## Context

`parse_source` charges `NODE_BYTES` per value and per code point, plus UTF-8 text length, against `MAX_EXPANDED_REQUEST_BYTES`. `estimated_value_bytes` walks the parsed `JVal` with the same numbers. Strings containing surrogates become `{"$codepoints": [...]}` (paired) or `{"$utf16": [...]}` (lone) in `encode_string`, adding an object, a key and an array. Rust vectors grow by doubling and start at a minimum of four slots, so a vector of `n` elements holds up to `next_power_of_two(max(n, 4))` slots.

## Goals / Non-Goals

**Goals:**

- Charge the encoded wrapper object, key bytes and array capacity for surrogate strings.
- Charge the vector capacity of the parse-time vectors: string code points (`Vec<u32>`), array items (`Vec<JVal>`) and object entries (`Vec<(Vec<u32>, JVal)>`).
- Keep the parser's incremental charge equal to `estimated_value_bytes` for inputs without duplicate keys.

**Non-Goals:**

- Replacing `JVal` and `serde_json::Value` with a domain `Value` enum.
- Modeling encoded wrappers other than surrogate strings (`$int`, `$num`, `$dict`, `$object`).

## Decisions

`vector_bytes(len, slot)` returns `0` for an empty vector and `len.max(4).next_power_of_two() * slot` otherwise; it models the std vector capacity after pushes. `string_payload_bytes(points)` charges the parsed code-point vector's capacity (`vector_bytes(len, 4)`) plus the encoded payload: UTF-8 text bytes for plain strings; for paired surrogates the object node, the 11-byte `$codepoints` key, the array node and the capacity of its number slots; for lone surrogates the object node, the 6-byte `$utf16` key, the array node and the capacity of its UTF-16 unit slots. The parser charges the same amounts after reading a string or a key, and charges the change in `vector_bytes` as array items and object entries are pushed.

## Risks / Trade-offs

- The estimate is slightly conservative: Rust's real capacity is at most the modeled power of two, and the model charges the code-point vector held in `JVal` rather than `encode_string`'s transient `Vec<u16>` of UTF-16 units.
- A body whose estimate grows past the budget is rejected earlier than before; valid requests under the budget keep their previous acceptance.
