# Proposal

## Why

`DR-0002` records the native install transaction and bounded upgrade design, and its Evidence and Revisit line says to revisit if a formal published release chain or Windows support becomes a requirement. The formal published release chain now exists and was exercised: the published `v0.3.0` and `v0.3.1` kits installed, upgraded and rolled back the macOS host service, and the published `v0.3.0`/`v0.3.1` Linux kits ran install, upgrade, rollback, reload, stop/start and purge on a temporary Debian bookworm amd64 virtual machine (recorded in DR-0003). The record does not yet mention this evidence.

## What Changes

- Extend `DR-0002` Evidence and Revisit with the 2026-12-28 published-chain evidence on macOS and Linux and its boundary (temporary Linux virtual machine, Windows unsupported).
- Add the `dr-0002-published-chain` OpenSpec Change.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a decision-record update with no product change.

### Modified Capabilities

None.

## Impact

- `docs/decisions/dr-0002-native-install-and-upgrade.md` and this OpenSpec Change. No code, release artifact or runtime state changes.
