# Design

## Context

A scan of `rust/crates` for `pub fn`, `pub const`, `pub static`, `pub struct`, `pub enum`, and `pub type` declarations whose names occur only at the declaration found eight items with no caller in the workspace. The crates are internal workspace libraries, so no external consumer relies on them.

## Goals / Non-Goals

**Goals:**

- Remove public items that no code in the workspace references.

**Non-Goals:**

- Changing behavior, CLI output, or the payload identity values.
- Removing items that only tests call.

## Decisions

- Delete each item in place rather than marking it deprecated or hidden; Git keeps the history.
- Leave the values that callers still read in place: `RELEASE_NAMESPACE` stays, only the alias `RELEASE_PRINCIPAL` goes.

## Risks / Trade-offs

A downstream consumer outside this workspace could name a removed library item; this repository ships a binary product, and the removed items are not part of the CLI or HTTP contract.
