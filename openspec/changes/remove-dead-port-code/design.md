# Design

## Context

`runtime::loopback` defines `reset_on_close` and `connect_reset_on_close` with no callers in any crate. `lifecycle::handoff` is the controller-side rolling handoff module; after DR-0002 the lifecycle uses stop/start supervision and nothing calls `lifecycle::handoff` or the four wrappers in `lifecycle.rs`. The remaining wrappers in `lifecycle.rs` forward to internal modules that callers import directly, so no other crate calls them either.

## Goals / Non-Goals

**Goals:**

- Remove modules and functions that no product path or test calls.

**Non-Goals:**

- Removing the serving-domain handoff protocol, which the listener still exposes.
- Changing any behavior or public CLI.

## Decisions

- Delete the dead files and declarations rather than keeping them behind a feature flag; Git keeps their history.
- Keep `pub mod` declarations for modules that have callers.

## Risks / Trade-offs

A wrapper may be used by an external consumer; this workspace is a binary product, so no published library API depends on it.
