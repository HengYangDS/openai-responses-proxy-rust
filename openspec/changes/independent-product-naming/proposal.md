# Proposal

## Why

The independent Rust product still names internal modules, functions, and tests with the `py`/`py_` abbreviation and explains several rules by reference to the earlier implementation (`bridge`, `recorder`, `original`, `ported`). These names and comments keep the code reading like a port.

## What Changes

- Rename the `py`, `pyobj`, `pyval`, `pyencode`, and `pyjson` modules and every `py_`-prefixed function and test to names describing their product role.
- Rewrite the remaining source comments that describe behavior as a port of an earlier implementation so they state the rule directly.

Out of scope: behavior changes, wire-contract literals (`PYTHON` environment filter and the upstream `User-Agent` value), archived OpenSpec Changes, and historical decision records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a naming and wording change.

### Modified Capabilities

None.

## Impact

- `rust/crates/` module files and source comments, and this OpenSpec Change.
