# Design

## Context

The repository has no Dependabot configuration. `.github/workflows/ci.yml` is a generated projection of `.config/ci/verification.cue` through the installed ETHOS CI model; changing it requires editing repository CUE inputs and projecting through `ethos lane project`, and the model provides no per-step `persist-credentials`, workflow `concurrency`, or action version comments.

## Goals / Non-Goals

**Goals:**

- Let Dependabot open update pull requests for the Cargo workspace under `rust/` and for GitHub Actions at `/`.

**Non-Goals:**

- Workflow `concurrency`, `persist-credentials: false`, action version comments, cargo-deny, SBOM, NOTICE files or a macOS runner. The first three need support in the installed ETHOS CI model, not repository edits to the generated workflow; the rest need installed tools or evidence not available in this change.

**Survey.** Dependabot is a native GitHub repository feature; its `dependabot.yml` schema needs no local dependency or workflow changes.

## Decisions

`.github/dependabot.yml` uses `version: 2` with two weekly `updates` entries: `package-ecosystem: github-actions` at directory `/`, and `package-ecosystem: cargo` at directory `/rust`. Each opens pull requests against the default branch and lets pull-request CI run the full Proof before merge.

## Risks / Trade-offs

- Dependabot pull requests consume CI runs; the default limit of five open pull requests per ecosystem bounds this.
- The generated workflow still lacks credential and concurrency controls until ETHOS supplies them; recorded here as a deferred gap.
