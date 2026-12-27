# Proposal

## Why

Several `protocol` doc comments still describe behavior relative to an unnamed source implementation (`defaults to ... in the source`, `the source raises`, `the source's error`), and the README describes the crate graph as following "the source product's dependency direction". A reader of the standalone product has no such source to consult.

## What Changes

- Rewrite the `protocol` doc comments for `error_payload`, `compact_request`, `recover_dialogue`, `project_input_content`, `project_assistant_text`, `project_input`, `reject` and `reject_exported` to state their behavior directly, remove the source-path comment in `replay/input.rs`, and rename the `reject` test.
- Reword the README workspace sentence and the `relay_stream` module doc to state the dependency direction and relay behavior without referencing another product.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol.rs`, `rust/crates/protocol/src/recovery.rs`, `rust/crates/protocol/src/replay.rs`, `rust/crates/protocol/src/replay/input.rs`, `rust/crates/protocol/src/replay/content.rs`, `rust/crates/relay/src/relay/relay_stream.rs`, `README.md`, and this OpenSpec Change.
