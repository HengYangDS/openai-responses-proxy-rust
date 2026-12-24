# Design

## Context

`lifecycle::py`, `relay::pyobj`, `protocol::protocol::pyencode`, `protocol::protocol::pyjson`, `protocol::protocol::pyval`, and `protocol::replay::pyval` carry `py` names, as do helper functions such as `py_eq`, `py_str_points`, `py_float_repr`, and `py_truthy`. A few comments still say "bridge", "recorder", "the original", or "ported".

## Goals / Non-Goals

**Goals:**

- Every internal module, function, and test name describes its role in the product.
- No source comment explains a rule by reference to the earlier implementation.

**Non-Goals:**

- Changing any behavior, marker name, error text, or wire value.
- Renaming the `PYTHON` environment-name filter or the upstream `User-Agent` literal.

## Decisions

- Module names: `lifecycle::py` → `lifecycle::encoded`; `relay::pyobj` → `relay::encoded`; `protocol::protocol::pyencode` → `protocol::protocol::encode`; `protocol::protocol::pyjson` → `protocol::protocol::json`; `protocol::protocol::pyval` → `protocol::protocol::request_id`; `protocol::replay::pyval` → `protocol::replay::values` with `values/cmp`.
- Function names describe their role: `py_eq` → `value_eq`, `py_str_points` → `string_points`, `py_float_repr` → `float_repr`, `py_truthy` → `truthy`, `py_int` → `int_value` (protocol) or `as_int` (relay), and similar per-module names.
- Comments that cite "the bridge" or "the recorder" describe the tagged value encoding directly; comments that cite "the original" describe the rule the code implements.

## Risks / Trade-offs

A mechanical rename can miss an import or shadow a local name; `cargo check`, clippy, and the full test suite run after the rename.
