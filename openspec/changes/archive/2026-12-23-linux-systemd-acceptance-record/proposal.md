# Proposal

## Why

The native install transaction's Linux systemd path had unit and fixture tests but no isolated acceptance run on a real x86_64 systemd host. On 2026-12-24 an isolated Debian bookworm amd64 OrbStack machine ran the built x86_64 release binary through the full user-unit lifecycle: install 0.1.0, unchanged, invalid asset refusal, upgrade 0.1.1, rollback 0.1.0, reload, `KillMode=control-group` stop/start, `uninstall --purge`, and final `not_installed`. The result should be recorded so readers can trace the Linux supervision contract in ADR-030 to its observed evidence.

## What Changes

- Add an `Unreleased` `Changed` entry to `CHANGELOG.md` recording the isolated Linux x86_64 systemd acceptance.
- Add ADR-031 to `rust/DECISIONS.md` recording the verification scope, observed behavior, and limits.

Out of scope: product code, release artifacts, signing chain changes, and modifying existing `0.1.0` entries.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this is a verification record only.

### Modified Capabilities

None.

## Impact

- `CHANGELOG.md`, `rust/DECISIONS.md`, and this OpenSpec Change record.
