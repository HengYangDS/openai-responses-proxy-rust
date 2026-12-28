# Design

## Context

`DR-0002` (accepted 2026-12-23) records the native install transaction, supervision and bounded upgrade, with unit and workspace-test evidence. Its Evidence and Revisit line names a formal published release chain as a revisit trigger. The 0.3.0 and 0.3.1 releases published signed `macos-arm64` and `linux-x86_64` kits; the macOS host service was installed, upgraded and rolled back with them, and the Linux lifecycle was exercised on a temporary Debian bookworm amd64 machine recorded in DR-0003.

## Goals / Non-Goals

**Goals:**

- Record the published-chain evidence in DR-0002 Evidence and Revisit and state its boundary.
- Keep the decision, alternatives and consequences unchanged.

**Non-Goals:**

- Changing product behaviour, release artifacts, or the existing DR-0002 decision text.
- Claiming Windows coverage or real-user-host Linux coverage.

**Survey.** No new module or capability is created; this is a decision-record text update.

## Decisions

- Add one paragraph to Evidence and Revisit naming the 2026-12-28 published-chain runs (macOS host service with v0.3.0/v0.3.1; Linux temporary Debian bookworm amd64 virtual machine with v0.3.0/v0.3.1 lifecycle, see DR-0003), rather than rewriting the record.
- State that Windows remains unsupported and untested.

## Risks / Trade-offs

- The Linux evidence rests on a temporary virtual machine, not a real user host; the record states this boundary.
