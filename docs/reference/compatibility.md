---
subject: openai-responses-proxy-rust:compatibility
role: reference
state: canonical
relations:
  part_of: README.md
---

# Compatibility and Recovery

Every request the listener accepts is projected to a provider-portable Responses form before it
leaves the loopback address, and upstream failures follow bounded recovery paths. This page states
the projection rules and the observable outcomes a client sees.

## Request projection

| Concern              | Behavior                                                                                                                                              |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Storage              | `store` is set to `false`.                                                                                                                            |
| Provider bindings    | `previous_response_id`, `conversation`, and `prompt_cache_key` are removed.                                                                           |
| Encrypted reasoning  | `reasoning.encrypted_content` is dropped from `include`; encrypted reasoning bodies are not decrypted.                                                |
| Agent messages       | Codex `agent_message` items are forwarded as the client sent them.                                                                                    |
| Tool calls           | `function_call` and `custom_tool_call` items are kept with their `function_call_output`, `custom_tool_call_output`, and `tool_search_output` results. |
| Reasoning and search | Reasoning, reference, and search items are dropped from the replay projection.                                                                        |
| Detached delivery    | Detached delivery items are projected with their declared delivery fields.                                                                            |

## Replay validation

A request whose conversation cannot be projected safely is refused before any upstream request:

- An unknown item type or a schema-drift item (for example `computer_call`, `shell_call`,
  `file_search_call`, `mcp_call`, or `code_interpreter_call`) is refused with `schema_drift` or
  `unknown_item_type`.
- An incomplete `local_shell_call` pair is refused with `incomplete_local_shell_pair`.
- A conversation whose projection would be empty is refused with `empty_portable_input`.

## Upstream failures

| Condition                                  | Behavior                                                                                                                                                                                             |
| ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Upstream `429`                             | The first response is relayed and a bounded cooldown is recorded for that upstream origin.                                                                                                           |
| Upstream `503` after retries are exhausted | The original error is relayed and a bounded cooldown is recorded for that upstream origin before the next probe.                                                                                     |
| Empty upstream response before content     | The client receives a local retryable `503` instead of a committed false success.                                                                                                                    |
| `response_failed`                          | Retried with shrinking, pair-safe projections up to `RESPONSE_FAILED_MAX_STAGES` (default `3`), within `RESPONSE_FAILED_COMPACTION_BUDGET` (default 512 KiB), ending with one dialogue-only attempt. |
| Invalid `input` variant                    | One smaller current-dialogue fallback is attempted, then recovery stops and the upstream error is relayed.                                                                                           |
| Lost upstream connection                   | Retried only when the request was never completely sent; otherwise the client receives `502 upstream_outcome_unknown`.                                                                               |

Cooldown and retry decisions are scoped to the named upstream origin, so one failing provider does
not pause traffic to another. Recovery values are listed in
[Configuration](configuration.md). Client routing is described in
[Connect a client](../guides/client-route.md).

## Platform requirements

The `linux-x86_64` release package is built on Debian bookworm and requires glibc 2.34 or newer.
The `macos-arm64` release package is built with a macOS 11 minimum deployment target.
