# Design

## Context

On 2026-12-29 the macOS host service running `v0.3.1` exercised the remaining lifecycle commands. `reload --port 8793` returned `state: reloaded` with old pid 80656 and new pid 72269, and `/healthz` reported `0.3.1` accepting at the new pid. `launchctl bootout gui/<uid>/openai-responses-proxy-rust.watchdog` left zero product processes and `/healthz` unreachable; `launchctl bootstrap` restored `/healthz` `0.3.1` accepting. `uninstall --purge --port 8793` returned `state: purged` and `command_removed: true`; the command link, plist, state directory and service were absent and no processes remained. A fresh `install` from the published `v0.3.1` kit restored `/healthz` `0.3.1` accepting, `doctor` passed all six checks, and `status` showed `running` `0.3.1`; with no retained predecessor `doctor` reports `rollback: unavailable`, as expected after a purge. Outputs are under `build/evidence/macos-lifecycle-0.3.1/` (`reload.json`, `stop-start.log`, `uninstall.json`, `reinstall.json`).

## Goals / Non-Goals

**Goals:**

- Make DR-0002's macOS lifecycle coverage statement match the observed runs.

**Non-Goals:**

- Changing product code or the Linux acceptance record in DR-0003.

**Survey.** No new module or capability is created; the change edits one evidence paragraph. `tool-survey` was run and showed no installed tool covering an in-repo decision-record update.

## Decisions

**Record the commands by observed result.** The paragraph names reload, launchd stop/start, purge and fresh install as exercised on macOS, and keeps the boundary that the Linux evidence is from a temporary virtual machine and Windows is unsupported and untested.

## Risks / Trade-offs

- The evidence files are local and untracked under `build/evidence/`, like the other acceptance evidence.
