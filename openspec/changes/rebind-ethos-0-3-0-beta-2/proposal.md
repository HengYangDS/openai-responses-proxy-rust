# Proposal

## Why

ETHOS 0.3.0-beta.2 was published on 2026-12-27, tagged `v0.3.0-beta.2` (annotated tag
`98945d50`, peeling to `86314cde`), with the release declaration
`ethos-0.3.0-beta.2.mise.toml`. The owner's rule R-68 asks every governed repository to move its
pin to each new ETHOS release at once (D-258, D-259). The release carries the pre-push hook fix
of Change `prepush-invocation-scope` and the transform repair of
`rebuild-host-bound-path`. This repository pins ETHOS 0.3.0-beta.1.

## What Changes

- Move `"github:HengYangDS/ethos"` in `.config/mise/config.toml` from 0.3.0-beta.1 to
  0.3.0-beta.2 and regenerate `.config/mise/mise.lock` with native `mise lock` for the declared
  platforms.
- Rebind the repository runtime to 0.3.0-beta.2 through `ethos hook install`.
- Record the move under `Unreleased` in `CHANGELOG.md`.

**BREAKING**: none. No document, gate or profile section changes.

Out of scope: the other tool pins; the Cargo lock; the generated pipelines, which follow the
ETHOS model; the publication to the forges and the Lane's retirement, which follow landing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None (`skip_specs: true`). The Change moves the pin, it changes no behaviour the specs state.

## Impact

`.config/mise/config.toml`, `.config/mise/mise.lock`, `CHANGELOG.md`, and the host's runtime
binding.
