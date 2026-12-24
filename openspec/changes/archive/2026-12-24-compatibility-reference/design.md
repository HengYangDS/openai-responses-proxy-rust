# Design

## Context

`protocol::replay::projection` forces `store=false`, removes `previous_response_id`, `conversation`, and `prompt_cache_key`, and drops `reasoning.encrypted_content` from `include`. `protocol::replay::items` declares the tool call and output pairings. `relay::exchange_retry` and `relay::exchange_recovery` own retry, cooldown, `response_failed` shrinking recovery, the dialogue-only input variant, and `502 upstream_outcome_unknown`. None of this is written for a reader outside the code.

## Goals / Non-Goals

**Goals:**

- One reference page whose rows match the named code modules at this head.

**Non-Goals:**

- Prescribing proxy-side provider configuration; the proxy stores no upstream or credential.
- Repeating CLI, configuration, or installation reference material.

## Decisions

The page is a reference under `docs/reference/`, listed in the reference index and documentation table, and added to `REQUIRED_DOCS` so the layout gate proves it exists.

## Risks / Trade-offs

Recovery details can drift from code; each row names the observable outcome, and the layout gate keeps the page in the closed set.
