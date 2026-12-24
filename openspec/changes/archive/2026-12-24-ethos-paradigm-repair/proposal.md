# Proposal

## Why

`ethos status` reports four repository-paradigm gaps: DR-0001's front matter order and date placement, `docs/decisions/README.md` lacks its record table, and `.config/ci/` has no native projection declaration for a Forge CI verification job.

## What Changes

- Rewrite DR-0001 front matter into the canonical key order with `date: 2026-12-23` and remove the body date line.
- Add the decision-record table to `docs/decisions/README.md`.
- Add the `ethos-ci-template-consistency-v1` CI projection declaration, its CUE parameter source, the GitHub runner executable declaration, and the generated GitHub Actions verification workflow.
- Record the repository parity repair in `CHANGELOG.md`.

Out of scope: product behavior, Rust code, release artifacts, and changes to existing decision rulings.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this is a repository-governance and documentation repair.

### Modified Capabilities

None.

## Impact

- `docs/decisions/`, `.config/ci/`, `.config/checks/ci-projection/`, `.github/workflows/ci.yml`, `CHANGELOG.md`, and this OpenSpec Change.
