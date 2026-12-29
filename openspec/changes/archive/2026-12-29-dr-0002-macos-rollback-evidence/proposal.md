# Proposal

## Why

DR-0002's Evidence and Revisit paragraph said the published `v0.3.0` and `v0.3.1` kits "installed, upgraded and rolled back the macOS host service" on 2026-12-28. The 2026-12-28 macOS run only installed `v0.3.0` and upgraded to `v0.3.1`; the rollback was exercised on the temporary Linux virtual machine. On 2026-12-29 the macOS host service was rolled back to `v0.3.0` and upgraded to `v0.3.1` again from the published kit, so the record can state the date and evidence accurately.

## What Changes

- Update the DR-0002 Evidence and Revisit paragraph: separate the 2026-12-28 install/upgrade from the 2026-12-29 rollback and re-upgrade, cite the local evidence path, and name what the macOS run did not exercise (reload, stop/start, uninstall).

## Capabilities

### New Capabilities

None; `skip_specs: true` records an evidence update with no capability change.

### Modified Capabilities

None.

## Impact

- `docs/decisions/dr-0002-native-install-and-upgrade.md` and the OpenSpec change files.
- No product code, release or service configuration changes.
