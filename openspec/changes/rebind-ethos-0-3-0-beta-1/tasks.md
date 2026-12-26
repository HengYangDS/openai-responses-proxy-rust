# Tasks

## 1. Pin and shared rule

- [ ] 1.1 Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.2.0 to
      0.3.0-beta.1 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.1 for the declared platforms and `mise lock --check --json` reports no
      problem.
- [ ] 1.2 Run `cargo update` in `rust/` and confirm the crates that were behind moved to the
      latest stable releases; done when `cargo build --locked` accepts the lock and the workspace
      tests pass.
- [ ] 1.3 Confirm `ethos lane repair-paradigm --apply` reports no required gap on the refreshed
      base; done when the shared design rule on derived measures and protected outcomes is in
      `openspec/config.yaml`, inherited from `json-codec-option` (b2e21e3).
- [ ] 1.4 Rebind the repository runtime to 0.3.0-beta.1 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.1 with no required gap.
- [ ] 1.5 Record the move under `Unreleased` in `CHANGELOG.md`; done when
      `ethos lane format --check --json` passes.

## 2. Verification

- [ ] 2.1 Check the repository on 0.3.0-beta.1; done when `mise run check` passes, the workspace
      tests pass and `ethos prove --readiness --execute` passes.
