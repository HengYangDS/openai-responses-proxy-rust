# Design

## Context

The repository has no Dependabot configuration. `.github/workflows/ci.yml` is a generated projection of `.config/ci/verification.cue` through the installed ETHOS CI model; the model pins actions by SHA without version comments and provides no per-step `persist-credentials` or workflow `concurrency`.

## Goals / Non-Goals

**Goals:**

- Let Dependabot open update pull requests for the Cargo workspace under `rust/`, targeting the accepted branch `dev`.

**Non-Goals:**

- GitHub Actions updates: Dependabot only updates SHA-pinned actions that carry a `# vX` version comment, and the ETHOS CI model emits none; adding that entry now would produce no pull requests.
- Workflow `concurrency`, `persist-credentials: false` and action version comments: these need support in the installed ETHOS CI model, not repository edits to the generated workflow.
- cargo-deny, SBOM and NOTICE files: they need installed tools or evidence not available in this change.
- Adding a macOS runner to the matrix: it is a one-line parameter change in `.config/ci/parameters.toml`, but this change has no hosted evidence for a second runner.

**Survey.** Dependabot is a native GitHub repository feature; its `dependabot.yml` schema needs no local dependency or workflow changes.

## Decisions

`.github/dependabot.yml` uses `version: 2` with one weekly `updates` entry: `package-ecosystem: cargo`, `directory: /rust`, `target-branch: dev`. The `dev` target keeps update pull requests on the accepted branch; `main` is the release branch updated only by accepted closeout. Pull-request CI runs the full Proof before merge.

## Risks / Trade-offs

- Dependabot pull requests consume CI runs; the default limit of five open pull requests bounds this.
- GitHub Actions pins receive no automated updates until the ETHOS CI model emits version comments; recorded here as a deferred gap.
