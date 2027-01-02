# Design

## Context

`encode_value` encodes an object whose keys contain surrogates as `{"$dict": [[key, value], ...]}` (each pair a two-element array) and an object whose keys read like a marker as `{"$object": {...}}`. The marker names live in `encode::MARKERS`; `marker_shaped` takes a map. The estimate already charges each object node, entry node, key payload, value and entry-vector capacity.

## Goals / Non-Goals

**Goals:**

- Charge the `$dict` wrapper object node and key bytes, the pairs array node and slots, and one pair array node with two slots per entry.
- Charge the `$object` wrapper object node and key bytes for marker-shaped objects.
- Keep the parser's incremental charge equal to `estimated_value_bytes` for duplicate-free input.

**Non-Goals:**

- Modeling plain-string `collect` capacity.

## Decisions

`encode::marker_shaped_names(&[&str]) -> bool` becomes the shared check and `marker_shaped` delegates to it. `object_wrapper_bytes(entries)` returns: for a surrogate key, `NODE_BYTES + 5 + NODE_BYTES + n * NODE_BYTES + n * 3 * NODE_BYTES` (`$dict` object, key, pairs array node, pairs slots, and per-pair array node with two slots); else for marker-shaped keys, `NODE_BYTES + 7` (`$object` object and key); else 0. `estimated_value_bytes` adds it and `Parser::object` charges it when the closing brace is read (a malformed or over-budget object still fails first).

## Risks / Trade-offs

- Conservative upper bound: pair slots and key text are charged as fixed nodes. Objects with surrogate or marker-shaped keys gain the wrapper bytes, so requests sitting within those bytes of the budget are now rejected with `request_expansion_limit`; all other valid requests keep their previous acceptance.
