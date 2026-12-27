# Tasks

## 1. Pin

- [x] 1.1 Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.3.0-beta.1 to
      0.3.0-beta.2 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.2 for the declared platforms and the lock check reports no problem.
      (2026-12-27: `mise lock` wrote ETHOS 0.3.0-beta.2 and pruned the 0.3.0-beta.1 entry;
      `mise lock --check --json` lists 2 entries with no problem.)
- [x] 1.2 Rebind the repository runtime to 0.3.0-beta.2 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.2 with no required gap.
      (2026-12-27: `ethos hook install --root <lane> --runtime <0.3.0-beta.2 runtime> --reason …`
      reported installed; the readiness proof reports `pass observed`.)
- [x] 1.3 Record the move under `Unreleased` in `CHANGELOG.md`; done when the lane format check
      passes. (2026-12-27: a bullet under `Unreleased` records the move; `ethos lane format
      --check --json` passes.)

## 2. Verification

- [x] 2.1 Check the repository on 0.3.0-beta.2; done when `mise run check` passes and the readiness
      proof passes. (2026-12-27 on commit 7bd0bbd: `mise run check` passed under host-admission
      ticket 31305, queued 20:44:47, admitted 20:44:47, released 20:44:51, exit 0; the task runs
      the lane format check; the readiness proof reports `pass observed`.)
