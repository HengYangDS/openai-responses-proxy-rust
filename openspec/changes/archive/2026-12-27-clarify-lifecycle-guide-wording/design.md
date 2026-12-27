# Design

## Context

The install guide summarizes `rollback` and `reload`. The command implementations return `unchanged` for a rollback whose target equals the installed version, and `reload` returns `started` unless the previous and new listener pids differ. The CLI help and CLI reference already describe the reload start case; the install guide should not contradict them.

## Goals / Non-Goals

**Goals:**

- The install guide's `rollback` and `reload` bullets match the observable command states (`unchanged`, `unavailable`, `reloaded`, `started`).

**Non-Goals:**

- Rewording the CLI help or CLI reference.
- Changing any command behavior.

## Decisions

**Minimal additions.** Keep the existing sentences and add the missing states in the same bullets.

## Risks / Trade-offs

- Documentation only; the wording follows the branches in `rust/crates/cli/src/cli/commands/lifecycle.rs`.
