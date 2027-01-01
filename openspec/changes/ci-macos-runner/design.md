# Design

## Context

`.config/ci/parameters.toml` declares `[github] runners = ["ubuntu-latest"]`, and `.config/ci/verification.cue` renders one matrix job per listed runner with `fail-fast: false`. The mise lock already contains `macos-arm64` tool entries.

## Goals / Non-Goals

**Goals:**

- Run the same locked verification on macOS as on Linux.

**Non-Goals:**

- Adding a Windows runner; Windows is still unsupported.
- Changing the supply checks or the proof gates.

**Survey.** The ETHOS CI model (`verification.cue`) accepts a list of runner names and was adopted earlier for this repository; no other tool is needed.

## Decisions

Set `runners = ["ubuntu-latest", "macos-latest"]` and regenerate the workflow through `ethos lane project`. Keep the existing `fail-fast: false` matrix so both operating systems report independently.

## Risks / Trade-offs

- GitHub Actions usage and macOS job time increase; the exact macOS cost and duration are unmeasured until the first run.
- A macOS-only dependency or test failure can fail CI that previously passed on Linux.
