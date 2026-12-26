# Design

## Context

`protocol::recovery::execution::sanitize` returns a `Sanitized` struct with four public fields. `reason` and `prompt_cache_key_removed` are written on every path but never read in the crate, so each field carries an `#[expect(dead_code, ...)]` that explains a ported shape rather than a use. In `lifecycle::native::adapter`, one function returns the macOS adapter under `#[cfg]`, the Linux adapter under `#[cfg]`, and then an `UnsupportedAdapter` block that is unreachable on the two supported platforms and needs `#[allow(unreachable_code)]` to compile.

## Goals / Non-Goals

**Goals:**

- No dead fields and no `#[allow]` suppression left in these two files.
- No behavior change: `sanitize` returns the same `body` and `input_dependencies` on every input; `adapter()` returns the same adapter on macOS and Linux, and `UnsupportedAdapter` on other targets.

**Non-Goals:**

- Changing recovery policy, error messages or the rejected-request reasons that callers outside `protocol` compute for themselves.
- Removing the remaining `#[expect(...)]` suppressions, which each name a real lint exception.

## Decisions

**`Sanitized`.** Keep only `body: Option<Vec<u8>>` and `input_dependencies: Value`. Drop the `failed(reason, prompt_cache_key_removed)` and `rejected(reason)` parameters that only populated the removed fields, and let `ok` take `body` and `input_dependencies`. `sanitize` no longer computes `prompt_cache_key_removed`, and the `project_input` error branch returns `failed()` without formatting the message it never read.

**Adapter selection.** Define `adapter()` once per target: macOS returns `macos::LaunchdAdapter`, Linux returns `linux::SystemdAdapter`, and every other target returns `UnsupportedAdapter`. Gate `UnsupportedAdapter` and its `ServiceAdapter` implementation with `#[cfg(not(any(target_os = "macos", target_os = "linux")))]`, so the supported builds carry no dead type.

## Risks / Trade-offs

- Removing `Sanitized` fields changes only crate-internal surface; no caller outside `protocol` constructs or reads `Sanitized`.
- The non-Mac/Linux branch is not compiled on the two supported platforms; the `UnsupportedAdapter` text stays unchanged so an unsupported build still reports the same refusal.
