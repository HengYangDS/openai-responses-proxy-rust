# Design

## Context

Encoded values represent a tuple as the marker object `{"$tuple": [item, ...]}`. Product code builds it with `json!({"$tuple": ...})` in several crates and reads it with `.get("$tuple").and_then(Value::as_array)`, which ignores sibling keys. `runtime::json_value::thaw_value` already recognizes `$tuple` for thawing, so the shared runtime module is the natural owner.

## Goals / Non-Goals

**Goals:**

- One owner in `runtime::json_value` for building and reading the `$tuple` marker.
- Reading accepts exactly the single-key marker and returns its items.

**Non-Goals:**

- Replacing `serde_json::Value` with a domain `Value` enum (later change).
- Changing `$tuple` truthiness, iteration, equality or repr in `relay::encoded`, `relay::telemetry`, `protocol::replay::values`, `protocol::recovery::diagnostic` or `runtime::json_value::thaw_value`.

## Decisions

`tuple_value(items: Vec<Value>) -> Value` builds `{"$tuple": items}`. `tuple_items(value: &Value) -> Option<&[Value]>` returns `Some` only when the value is an object with exactly one key `$tuple` whose value is an array. Callers keep their own fallbacks and error shapes: `relay::exchange::tuple_pair` still swallows a malformed body, `relay::downstream` still defaults a missing payload, `cli::status` still defaults to not ok, and `relay::responses` still returns the same index error.

## Risks / Trade-offs

- Unpackers that previously tolerated a map with a `$tuple` key plus other keys now treat it as a non-tuple. No product encoder produces such a map.
