# Design

## Context

ETHOS reports four non-blocking paradigm gaps on the accepted repository: `document-metadata-keys` and `decision-record-form` on DR-0001, `decision-record-form` on the decisions index, and `pipeline-proof` for a missing CI projection. All repairs preserve existing product behavior.

## Goals / Non-Goals

**Goals**

- Bring DR-0001 and the decisions index into the documented five-section decision-record form.
- Declare the CI projection and generate the GitHub workflow through `ethos lane project`.

**Non-Goals**

- No change to product code, release signing, or decision rulings.
- No GitLab workflow; the repository publishes from GitHub.

## Decisions

### D1. Repair DR-0001 in place

The docs-registry contract allows the Change that brings a repository into the form to move metadata into the required order, add `date`, and remove the body date line without changing the ruling.

### D2. Use the installed verification CUE model

`.config/ci/verification.cue` binds the ETHOS common verification model. `.config/ci/pipeline.cue` is the repository CUE source, `.config/ci/parameters.toml` supplies parameters, `.config/ci/runners.toml` declares the runner-provided `mkdir`, and `.github/workflows/ci.yml` is the generated projection. `ethos lane project --check` verifies no drift.

## Risks / Trade-offs

- [GitHub-hosted runners may lack a tool needed by the project] → the workflow installs the locked mise supply first; any CI failure must be resolved in the Change before its pipeline proof is claimed.

## Migration Plan

Revert this Change's files if the paradigm repair needs correction.
