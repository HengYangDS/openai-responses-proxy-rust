# Design

## Context

On 2026-12-28 the macOS host service was installed from the published `v0.3.0` kit and upgraded to `v0.3.1`; rollback, reload, stop/start and purge were exercised only on the temporary Debian bookworm amd64 machine recorded in DR-0003. On 2026-12-29 the host service ran `rollback --to-release 0.3.0 --port 8793` (exit 0, `from_release: 0.3.1`; `/healthz` showed `0.3.0` accepting; `doctor` passed all six checks; `status` showed `running` `0.3.0`), then `install` from the downloaded published `v0.3.1` kit (exit 0; `/healthz` showed `0.3.1` accepting; `doctor` passed all six checks; `status` showed `running` `0.3.1`; generation `c76db1cc` active with `0bdc66ca` as predecessor). Outputs are saved under `build/evidence/macos-lifecycle-0.3.1/rollback.json` and `upgrade.json`.

## Goals / Non-Goals

**Goals:**

- Make DR-0002's macOS evidence statement match the observed runs and their dates.

**Non-Goals:**

- Re-running the Linux acceptance or changing DR-0003.
- Claiming macOS reload, stop/start or uninstall coverage.

**Survey.** No new module or capability is created; the change edits one evidence paragraph. `tool-survey` was run and showed no installed tool covering an in-repo decision-record update.

## Decisions

**Record the two runs separately.** The 2026-12-28 evidence stands for install and upgrade; the 2026-12-29 run adds rollback and re-upgrade. The paragraph names reload, stop/start and uninstall as not exercised on macOS so the boundary matches the evidence.

## Risks / Trade-offs

- The evidence files are local and untracked under `build/evidence/`, like the other acceptance evidence; the decision record cites the path.
