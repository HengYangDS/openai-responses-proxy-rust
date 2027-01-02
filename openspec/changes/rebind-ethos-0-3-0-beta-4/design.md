# Design

## Context

`.config/mise/config.toml` declares `github:HengYangDS/ethos` at 0.3.0-beta.3 beside the
other pinned tools. `.config/mise/mise.lock` locks the ETHOS archives for the declared
platforms with provenance.

## Goals / Non-Goals

**Goals:**

- The pin names 0.3.0-beta.4 and the lock holds its archives.
- `ethos status --json` on 0.3.0-beta.4 reports no required gap.

**Non-Goals:**

- Changing any document, gate or profile section.
- Changing the other tool pins or the generated pipelines.

## Decisions

### 1. One Change for the pin

R-68 moves the pin at once. The pin is one line in the mise configuration plus the lockfile that
native `mise lock` regenerates.

### 2. The runtime rebinds through the product's activation route

`ethos hook install --runtime <0.3.0-beta.4 runtime> --reason ...` selects the 0.3.0-beta.4
runtime and records the rollback digest.

## Risks / Trade-offs

- A new release can change behaviour the gates rely on -> the Change lands only after the check,
  readiness and the full proof pass on the lane head.
