# Tasks

## 1. Pin

- [x] 1.1 Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.3.0-beta.2 to
      0.3.0-beta.3 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.3 for the declared platforms and `mise lock --check --json` reports
      no problem. (2026-12-28: `mise lock` wrote ETHOS 0.3.0-beta.3 into `mise.lock` and pruned
      the 0.3.0-beta.2 entry; the lock check reports no problem.)
- [x] 1.2 Rebind the repository runtime to 0.3.0-beta.3 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.3 with no required gap.
      (2026-12-28: `ethos hook install --root <lane> --runtime <0.3.0-beta.3 runtime> --reason …`
      reported installed; `ethos status --json` reports runtime 0.3.0-beta.3 with no required gap.)
- [x] 1.3 Record the move under `Unreleased` in `CHANGELOG.md`; done when the Lane format check
      passes. (2026-12-28: the `[Unreleased]` `Changed` section of `CHANGELOG.md` carries the pin
      move; the Lane format check reports `pass passed`.)

## 2. Verification

- [x] 2.1 Check the repository on 0.3.0-beta.3; done when `mise run check` passes and
      `ethos prove --readiness --execute` passes. (2026-12-28 on commit 153482a: `mise run check`
      passed under host-admission ticket 54110, queued 13:53:37, admitted 13:57:27, released 13:57:31, exit 0; the
      readiness proof reports `pass observed`.)
