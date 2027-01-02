# Tasks

## 1. Pin

- [x] 1.1 Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.3.0-beta.3 to
      0.3.0-beta.4 and regenerate `.config/mise/mise.lock` with native `mise lock`; done when the
      lock holds 0.3.0-beta.4 for the declared platforms and `mise lock --check --json` reports
      no problem. (2027-01-02: the ETHOS entry of `mise.lock` carries the 0.3.0-beta.4 version, checksums, URLs and asset ids that native `mise lock` wrote in toolchain-management for the same release; `mise lock --check --json` reports no problem on linux-x64 and macos-arm64.)
- [x] 1.2 Rebind the repository runtime to 0.3.0-beta.4 with `ethos hook install` and record the
      rollback digest; done when `ethos status --json` reports 0.3.0-beta.4 with no required gap. (2027-01-02: `ethos hook install` reported installed; rollback digest 043c103534eaceb8.)
- [x] 1.3 Record the move under `Unreleased` in `CHANGELOG.md`; done when the Lane format check
      passes. (2027-01-02: the `Unreleased` section carries the pin move; the Lane format check passes.)

## 2. Verification

- [x] 2.1 Check the repository on 0.3.0-beta.4; done when `mise run check` passes and
      `ethos prove --readiness --execute` passes. (2027-01-02: `mise run check` (ethos lane format --check) passed; readiness pass observed, 12 gates.)
