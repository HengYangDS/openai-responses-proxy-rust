# Proposal

## Why

The `reload` help text still says "Hand off the installed service", wording left from the serving handoff protocol that DR-0004 removed. The command now restarts the supervised runtime or starts it when stopped; `docs/reference/cli.md` already states both, and `docs/guides/install.md` states the restart. The CLI reference's `rollback` row also understates the command: `rollback --to-release X.Y.Z` converges on one explicit installed or retained release, which the help text states.

## What Changes

- Reword the `reload` line in the root help and the `reload` command help to "Restart the supervised runtime, or start it when stopped."
- Reword the `rollback` row in `docs/reference/cli.md` to match the command help.
- No code behavior, signature or test changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/cli/src/cli/help.rs`, `docs/reference/cli.md`, and this OpenSpec Change.
