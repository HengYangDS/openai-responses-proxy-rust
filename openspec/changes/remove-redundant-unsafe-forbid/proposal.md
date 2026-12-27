# Proposal

## Why

Seven module files repeat `#![forbid(unsafe_code)]` even though every crate opts into the workspace lint table where `unsafe_code = "forbid"` already applies to the whole crate. The duplicated attributes are a second declaration of the same rule, and the crate roots that lack them are equally protected, so the attributes are inconsistent as well as redundant.

## What Changes

- Remove the seven module-level `#![forbid(unsafe_code)]` attributes; the workspace lint remains the single declaration.
- No code, signature, or behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a lint-configuration-only change with no capability change.

### Modified Capabilities

None.

## Impact

- Seven files under `rust/crates/{cli,lifecycle,protocol,relay,serving}/src/` and this OpenSpec Change.
