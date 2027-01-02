# Tasks

## 1. Pin

- [ ] 1.1 Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.3.0-beta.3 to
      0.3.0-beta.4 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.4 for the declared platforms and `mise lock --check --json` reports
      no problem.
- [ ] 1.2 Rebind the repository runtime to 0.3.0-beta.4 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.4 with no required gap.
- [ ] 1.3 Record the move under `Unreleased` in `CHANGELOG.md`; done when the Lane format check
      passes.

## 2. Verification

- [ ] 2.1 Check the repository on 0.3.0-beta.4; done when `mise run check` passes and
      `ethos prove --readiness --execute` passes.
