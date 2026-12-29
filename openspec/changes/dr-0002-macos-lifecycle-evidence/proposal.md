# Proposal

## Why

DR-0002 records that the macOS runs did not exercise reload, stop/start or uninstall. On 2026-12-29 those commands were exercised on the macOS host service with the published `v0.3.1` kit: reload replaced the listener pid, launchd stop removed every process and start restored service, and `uninstall --purge` removed the command, agent, service and state before a fresh install of `v0.3.1` restored service.

## What Changes

- Update the DR-0002 Evidence and Revisit paragraph with the macOS reload, stop/start, uninstall purge and fresh reinstall results and the local evidence path.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an evidence update with no capability change.

### Modified Capabilities

None.

## Impact

- `docs/decisions/dr-0002-native-install-and-upgrade.md` and the OpenSpec change files.
- No product code, release or service configuration changes.
