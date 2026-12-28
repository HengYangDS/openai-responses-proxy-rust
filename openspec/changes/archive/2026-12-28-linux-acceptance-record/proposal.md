# Proposal

## Why

`DR-0003` records Linux x86_64 systemd acceptance from a 2026-12-24 run against locally built and locally signed 0.1.0/0.1.1 fixtures, and its Evidence and Revisit line asks for a revisit after the formal published release chain is exercised. On 2026-12-28 the published `v0.3.1` release chain was exercised on a temporary OrbStack Debian bookworm amd64 machine with systemd PID 1 and a lingering user manager: the published `v0.3.0` kit installed, `v0.3.1` upgraded it, a rollback returned to `0.3.0`, `reload` replaced the listener pid, `systemctl --user stop/start` cleared and restored every process, and `uninstall --purge` removed the unit, command link, state and process while leaving only `lifecycle.lock` and `watchdog.log`. The decision record does not yet mention this run.

## What Changes

- Add the 2026-12-28 published-chain acceptance run to `DR-0003` Context, Consequences and Boundary, and Evidence and Revisit, keeping the existing 2026-12-24 record intact and stating that the run used a temporary virtual machine, not a real user host.
- Add the `linux-acceptance-record` OpenSpec Change.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a decision-record update with no product change.

### Modified Capabilities

None.

## Impact

- `docs/decisions/dr-0003-linux-systemd-acceptance.md` and this OpenSpec Change. No code, release artifact or runtime state changes.
