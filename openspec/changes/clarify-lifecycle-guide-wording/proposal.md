# Proposal

## Why

The install guide describes `rollback` only as returning to the retained predecessor and `reload` only as restarting the supervised runtime. The commands also report `unchanged` when `--to-release` equals the installed release, and `reload` starts the supervised runtime when it is stopped. The CLI help and reference already state the wider behavior.

## What Changes

- In `docs/guides/install.md`, note that `rollback --to-release` reports `unchanged` when the requested release is already installed, and that `reload` starts the supervised runtime when it is stopped.
- No code, signature, or behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `docs/guides/install.md` and this OpenSpec Change.
