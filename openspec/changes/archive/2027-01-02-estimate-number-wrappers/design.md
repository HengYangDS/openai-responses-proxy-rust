# Design

## Context

`estimated_value_bytes` and `parse_source` charge `NODE_BYTES` for each number. `encode_value` returns a plain number when it fits (`i64` for integers, finite non-negative-zero `f64` for floats) and otherwise builds a marker object: `{"$int": token}` or `{"$num": "NaN" | "Infinity" | "-Infinity" | "-0"}`.

## Goals / Non-Goals

**Goals:**

- Charge the marker object node, the marker key bytes and the text bytes for integers outside `i64` and for non-finite or negative-zero floats.
- Keep the parser's incremental charge equal to `estimated_value_bytes` for inputs without duplicate keys.

**Non-Goals:**

- Modeling `$dict` and `$object` wrapper objects or plain-string `collect` capacity.

## Decisions

`number_wrapper_bytes(value)` returns 0 for numbers encoded inline; otherwise `NODE_BYTES + key.len() + NODE_BYTES + text.len()` with key `$int` (4 bytes) or `$num` (4 bytes) and the encoded text (`token` for `$int`; `NaN`, `Infinity`, `-Infinity` or `-0` for `$num`). `estimated_value_bytes` adds it to `NODE_BYTES`, and `Parser::value` charges it after parsing the number. `Parser::number` keeps the existing `-0` integer normalization to `0`; negative zero as a float (`-0.0`, `-0e0`) takes the `$num` branch, matching `encode_value`.

## Risks / Trade-offs

- Conservative estimate only: inline numbers keep one node, wrapped numbers gain the exact wrapper. Valid requests under the budget keep their previous acceptance.
