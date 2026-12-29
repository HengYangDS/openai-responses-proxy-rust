# Proposal

## Why

A read-only audit of the protocol request-recovery paths at `12bdfd1` found one defect:

`recover_response_failed` and `recover_capacity` replace `exchange.attempt_body` with a compacted body returned by `protocol::recovery::compact_request`, but leave `exchange.input_dependencies` at the original request's indices. `compact_request` and `recover_dialogue` remap the dependencies locally with `Deps::retain` and discard the result; only `input_recovery::build_recovery` returns updated dependencies, and only `recover_input_variant` stores them. After a successful first `response_failed` compaction, a second `400 response_failed` stage calls `compact_request` and then `recover_dialogue` with the stale original indices against the shorter body. A stale required index larger than the compacted input length reaches `execution::try_build`, where `input_items[index as usize]` panics with `index out of bounds`; reproduced with a temporary crate on a body whose required agent message at index 2 survived compaction into a 2-item body. Stale indices that stay in range can also make `Deps::allows` admit or reject the wrong cut.

## What Changes

- Return the remapped dependencies from `execution::compact_request` and `execution::recover_dialogue` as the third tuple element.
- Store the returned dependencies into `exchange.input_dependencies` after each successful response-failed compaction, response-failed dialogue and capacity recovery in the relay.
- Bounds-check retained indices in `execution::try_build` and return `INDEX_OUT_OF_RANGE`, matching `input::build_recovery`, instead of panicking.
- Add regression tests for the returned dependencies and the bounds check.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a targeted defect fix with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/recovery/execution.rs`, `rust/crates/protocol/src/recovery.rs`, `rust/crates/relay/src/relay/exchange_recovery.rs` and relay tests.
- Recovery requests that pass through more than one stage after compaction evaluate dependencies against current indices; malformed dependency indices produce an error instead of a panic. Wire behaviour on success is unchanged.
