# Proposal

## Why

The install guide describes `rollback` only as returning to the retained predecessor and `reload` only as restarting the supervised runtime. The commands also report `unchanged` when `--to-release` equals the installed release, and `reload` reports `started` rather than `reloaded` when the listener pid does not change (including when the runtime was stopped). The CLI help and reference state the reload start case.

## What Changes

- In `docs/guides/install.md`, note that `rollback --to-release` reports `unchanged` when the requested release is already installed, and that `reload` reports `reloaded` only when the listener pid changes and `started` otherwise.
- No code, signature, or behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `docs/guides/install.md` and this OpenSpec Change.
