# Proposal

## Why

The request body is parsed into a full `JVal` tree before `estimated_value_bytes` checks the 64 MiB expansion limit. A small pathological JSON body can therefore allocate hundreds of MiB transiently before the request is rejected.

## What Changes

- Add `parse_json_bounded` to `protocol/src/protocol/json.rs`; it charges the same expansion estimate per parsed node and string/key payload while parsing and stops with `ParseFailure::ExpansionLimit` once the budget is exceeded, while `parse_json` keeps its unbounded behavior.
- Use the bounded parser in `replay/projection.rs::finite_loads` and `recovery/json.rs::parse`, keeping the existing invalid/expansion rejection reasons.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/replay/projection.rs`, `rust/crates/protocol/src/recovery/json.rs`.
- Requests whose expanded tree exceeds the limit are rejected during parsing rather than after building the full tree. An over-budget prefix reports `request_expansion_limit` even if a later token is invalid or non-finite; duplicate-heavy inputs may also reject earlier than their deduplicated estimate.
