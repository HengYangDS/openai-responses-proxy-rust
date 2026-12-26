# Tasks

## 1. Pin and shared rule

- [x] 1.1 Move
      (2026-12-26: `mise lock` wrote the ETHOS entry 0.3.0-beta.1 for linux-x64 and macos-arm64 and pruned 1 stale entry; `mise lock --check --json` reports 2 targets with no problem.) `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.2.0 to
      0.3.0-beta.1 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.1 for the declared platforms and `mise lock --check --json` reports no
      problem.
- [x] 1.2 Run
      (2026-12-26: `cargo update` moved cc to 1.16.0, proc-macro2 to 1.0.109, thiserror and thiserror-impl to 2.0.24; `cargo test --manifest-path rust/Cargo.toml --workspace --locked` passed all 17 test binaries.) `cargo update` in `rust/` and confirm the crates that were behind moved to the
      latest stable releases; done when `cargo build --locked` accepts the lock and the workspace
      tests pass.
- [x] 1.3 Confirm
      (2026-12-26: the rule arrived with `json-codec-option` (b2e21e3); after refresh-base onto faf6cea the lane carries it in `openspec/config.yaml` and `ethos prove --readiness --execute` reports `pass observed`.) `ethos lane repair-paradigm --apply` reports no required gap on the refreshed
      base; done when the shared design rule on derived measures and protected outcomes is in
      `openspec/config.yaml`, inherited from `json-codec-option` (b2e21e3).
- [x] 1.4 Rebind
      (2026-12-26: `ethos hook install --root <lane> --runtime <0.3.0-beta.1 runtime> --reason …` installed the hooks and the runtime pointer names 0.3.0-beta.1; rollback digest 2e61104bf81e7deb… (0.2.0); `ethos status --json` reports `pass ready`.) the repository runtime to 0.3.0-beta.1 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.1 with no required gap.
- [x] 1.5 Record
      (2026-12-26: the `[Unreleased]` `Changed` block in `CHANGELOG.md` carries the ETHOS 0.3.0-beta.1 and crate moves; `ethos lane format --check --json` passes under ticket 01798302754015638000-21818.) the move under `Unreleased` in `CHANGELOG.md`; done when
      `ethos lane format --check --json` passes.

## 2. Verification

- [x] 2.1 Check
      (2026-12-27 on commit 93aebae9: `mise run check` passed under host-admission ticket 01798302754015638000-21818, exit 0; `cargo test --workspace --locked` passed; `ethos prove --readiness --execute` reports `pass observed`.) the repository on 0.3.0-beta.1; done when `mise run check` passes, the workspace
      tests pass and `ethos prove --readiness --execute` passes.
