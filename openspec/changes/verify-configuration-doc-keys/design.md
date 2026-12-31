# Design

## Context

`runtime_environment()` returns the prefixed names from `ENVIRONMENT_KEYS`. The configuration reference documents each variable in Markdown tables, plus one prose mention of the bare prefix.

## Goals / Non-Goals

**Goals:**

- Fail the runtime tests when a documented key is missing from the table or a table key is missing from the reference.

**Non-Goals:**

- Checking defaults, ranges or descriptions in the Markdown tables; those remain prose.
- Checking other documentation pages.

**Survey.** One test using the standard library and `include_str!`; no dependency or new mechanism.

## Decisions

The test includes `docs/reference/configuration.md` at compile time, splits it on characters outside `A-Z`, `0-9` and `_`, keeps tokens that start with `OPENAI_RESPONSES_PROXY_RUST_` and have a non-empty suffix, and compares that set with `runtime_environment()`. The bare prefix mention has no suffix and is excluded.

## Risks / Trade-offs

- `include_str!` makes the test binary depend on the Markdown file; editing the reference recompiles the runtime tests, which is negligible.
- Renaming the product prefix would require updating the literal in the test; `identity::ENVIRONMENT_PREFIX` is used instead so the literal does not repeat.
