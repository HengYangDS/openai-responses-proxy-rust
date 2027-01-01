# Design

## Context

`.config/ci/parameters.toml` declares `[github] runners = ["ubuntu-latest"]`, and `.config/ci/verification.cue` renders one `verify` job with a `matrix.os` axis producing `verify (ubuntu-latest)` and `verify (macos-latest)` under `fail-fast: false`. The mise lock carries `macos-arm64` entries for the `github:HengYangDS/ethos` tool; the Rust tool uses the core backend. GitHub's `macos-latest` label is arm64 today.

## Goals / Non-Goals

**Goals:**

- Run the same locked verification on macOS as on Linux.

**Non-Goals:**

- Adding a Windows runner; Windows is still unsupported.
- Changing the supply checks or the proof gates.

**Survey.** The ETHOS CI model (`verification.cue`) accepts a list of runner names and was adopted earlier for this repository; no other tool is needed.

## Decisions

Set `runners = ["ubuntu-latest", "macos-latest"]` and regenerate the workflow through `ethos lane project`. Keep the existing `fail-fast: false` matrix so both operating systems report independently. The job requires an arm64 macOS image because the lockfile has only `macos-arm64`; if GitHub moves the `macos-latest` alias to x64, `mise install --locked` fails and the label must be pinned explicitly.

## Risks / Trade-offs

- GitHub Actions usage and macOS job time increase; the exact macOS cost and duration are unmeasured until the first run. A cold macOS arm64 run may hit a per-gate timeout (`rust-lint` 900 s, `rust-test` 1800 s) before the 60-minute job timeout; read gate durations from the first run before changing them.
- A macOS-only dependency or test failure can fail CI that previously passed on Linux.
- The macOS check gates landing only if the repository's GitHub ruleset requires status checks; the active ruleset `accepted and release branches` (id 30626791) currently carries only `deletion` and `non_fast_forward`, so neither `verify (ubuntu-latest)` nor `verify (macos-latest)` is required today. Adding required checks is a GitHub settings decision for the owner, outside the repository.
