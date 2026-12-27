# Design

## Context

`protocol::protocol::error_payload` is the one constructor of the `{"error":{"message","type","code","reason","attempts"}}` wire shape. Two exhaustion variants were separate functions with the same name in different crates: `protocol::recovery::exhausted_payload` with code `response_failed_recovery_exhausted`, and `relay::sse::exhausted_payload` with code `stream_pre_content_exhausted`. Meanwhile relay imported the protocol module as `live_response` in four files and as `replay_response` in `responses.rs`.

## Goals / Non-Goals

**Goals:**

- One protocol module owns every wire error-payload builder.
- Each exhausted payload has a name that says which exhaustion it reports.
- Relay imports the protocol module under one name.

**Non-Goals:**

- Changing any payload's message, type, code, `attempts` field or the HTTP status sent with it.
- Collapsing the individual `error_payload` call sites into named builders for every relay error; their message, type and code arguments remain the callers' vocabulary.
- Renaming telemetry events or metrics (`stream_pre_content_exhausted` and `response_failed_recovery_exhausted` still appear as telemetry names).
- Extracting the retry/recovery decision (candidate 5).

## Decisions

**Named builders live beside `error_payload`.** `recovery_exhausted_payload(attempts: i64)` and `stream_pre_content_exhausted_payload(attempts: i64)` are added to `protocol/src/protocol.rs`, each delegating to `error_payload` with the existing message, the `upstream_unavailable` type, the existing code and `Some(attempts)`. A test in `protocol.rs` asserts both exact JSON strings, replacing the test moved from `recovery.rs`.

**One import name in relay.** The relay modules that build error payloads import `crate::protocol::protocol` under its own name and replace every `live_response::` and `replay_response::` call with `protocol::`; `telemetry.rs` keeps its direct submodule imports unchanged.

**Callers use the moved builders directly.** `exchange_recovery::exhaust_response_failed` calls `protocol::recovery_exhausted_payload(attempts)` and `relay_stream` calls `protocol::stream_pre_content_exhausted_payload(outcome.attempts)`; both old `exhausted_payload` wrappers are deleted.

## Risks / Trade-offs

- Purely internal refactor; no wire or CLI change, and exact-JSON tests pin both exhausted payloads.
- The protocol crate's public `recovery::exhausted_payload` disappears; the relay crate is its only consumer in the workspace.
