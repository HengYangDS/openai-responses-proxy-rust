# Design

## Context

The CLI rejects an undeclared first argument in `application::run`, before `commands::dispatch` runs, so dispatch's `_` arm is unreachable from a command line. ADR-021 relies on that ordering when it waives the Python `dispatch` "not implemented" raise as unreachable through Cyclopts, but no Rust test pins the equivalent refusal.

## Goals / Non-Goals

**Goals:**

- Pin the refusal order: an unknown subcommand exits 2 and prints `unknown command: <name>` on standard error.

**Non-Goals:**

- Change dispatch, the argument grammar, or any product behavior.
- Prove parity between the Python message text and the Rust message text; the recorded cases do not cover this path.

## Decisions

Add one integration test beside `unknown_arguments_fail_with_usage` in `rust/crates/cli/tests/cli.rs`, driving the built binary with `bogus` and asserting exit status 2 and the exact standard-error line.

## Risks / Trade-offs

If the argument grammar ever routes an unknown command into dispatch, this test fails and points at the ordering the ADR depends on. No other risk: the test reads only the binary's output.
