# Design

## Context

`finite_loads` and `recovery/json.rs` decode bytes to `Vec<char>`, call `parse_json` to build a full `JVal` tree, then compare `estimated_value_bytes(&parsed)` with `MAX_EXPANDED_REQUEST_BYTES` (64 MiB). The tree can expand far beyond the input before that comparison runs.

## Goals / Non-Goals

**Goals:**

- Reject over-budget expanded trees while parsing, without building the rest of the tree.

**Non-Goals:**

- Changing the wire grammar, `JVal` shape, encoded output, or the limit constant.
- Removing the UTF-16/UTF-32/UTF-8 decoding allocation or introducing a streaming JSON parser.

**Survey.** `tool-survey` is not needed for an internal parser change; the repository already owns `json.rs` and `estimated_value_bytes`.

## Decisions

`Parser` gains an optional byte budget and a `spent` counter. `value` charges `size_of::<serde_json::Value>()` for the node it is about to build; a string charges `string_payload_bytes`; an object charges each key's node and payload. `charge` returns failure and sets an `exceeded` flag on overflow. `parse_json_bounded` returns `Result<JVal, ParseFailure>` with `ParseFailure::{Invalid, ExpansionLimit}`; `parse_json` calls the same parser without a budget. `finite_loads` maps `ExpansionLimit` to `request_expansion_limit` and `Invalid` to `invalid_json`; `recovery/json.rs::parse` maps both failures to `None` as before.

Duplicate object keys: the parser currently replaces an earlier value, so the final tree is smaller than the nodes parsed. The bounded parser keeps charging the replaced node, so a duplicate-heavy input can hit the budget earlier than the final estimate would; this is stricter and only affects inputs already near the limit.

When the budget is exhausted before a later syntax error or non-finite number is reached, the request reports `request_expansion_limit` (413) instead of `invalid_json` (400); this precedence change is deliberate and covered by a test.

## Risks / Trade-offs

- A duplicate-heavy document close to the limit may now be rejected as `request_expansion_limit` even if its deduplicated tree fits; ordinary duplicate keys are tiny.
- For ASCII and BMP strings, `string_payload_bytes` charges UTF-8 bytes while `JVal::Str` stores four-byte `u32` points, so string-heavy documents can still allocate about two to four times the charged payload before the budget stops them; `decode_json_bytes` also allocates a separate `Vec<char>`. A single huge string allocates its `Vec<u32>` before its payload is charged.
