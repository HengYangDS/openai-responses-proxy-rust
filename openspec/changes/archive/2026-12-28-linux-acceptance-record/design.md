# Design

## Context

`DR-0003` (accepted 2026-12-24) records an isolated Linux systemd acceptance run with locally built binaries and locally signed fixtures. Its Evidence and Revisit line says to revisit after the formal published release chain is exercised on a real user host. The 0.3.1 release then produced signed `linux-x86_64` packages, and on 2026-12-28 the published v0.3.0 and v0.3.1 kits were exercised on a temporary OrbStack Debian bookworm amd64 machine. Local evidence is under `build/evidence/linux-accept-0.3.1/`.

## Goals / Non-Goals

**Goals:**

- Record the published-chain run in DR-0003 as observed acceptance evidence.
- Keep the record honest about its boundary: a temporary virtual machine, not a real user host.

**Non-Goals:**

- Changing product behaviour, release artifacts, or the 2026-12-24 record.
- Claiming real-user-host coverage.

**Survey.** No new module or capability is created; this is a decision-record text update.

## Decisions

- Add the 2026-12-28 run as a second paragraph in Context and extend the Boundary and Evidence sections, rather than rewriting the record or opening a new DR, because it exercises the same decision's revisit condition.
- Name the observed steps concisely: published v0.3.0 install, v0.3.1 upgrade, rollback to 0.3.0, reload pid change, systemctl stop/start, purge uninstall leaving only `lifecycle.lock` and `watchdog.log`, and status `not_installed`.

## Risks / Trade-offs

- The record cites local evidence under `build/evidence/linux-accept-0.3.1/`, which is not tracked; the same boundary applies as the 2026-12-24 entry.
