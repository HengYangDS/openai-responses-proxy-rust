# Tasks

## 1. ETHOS pin and runtime

- [x] 1.1 Move `github:HengYangDS/ethos` in `.config/mise/config.toml` to `0.2.0`, regenerate `.config/mise/mise.lock` with native `mise lock`, and verify `mise lock --check --json` reports the declared platforms conforming
- [x] 1.2 Converge the hook runtime with `ethos hook install --runtime` and verify `ethos status --json` reports ETHOS `0.2.0` with no required gap

## 2. Record and verify

- [x] 2.1 Add the `Unreleased` pin-move entry to `CHANGELOG.md` and verify `ethos lane format --check --json` passes
- [ ] 2.2 Run full repository Proof on the lane head and verify all gates pass

Workflow follow-up: land the Change, publish the landing, and retire the Work Lane.
