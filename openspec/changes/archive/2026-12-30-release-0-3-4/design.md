# Design

## Context

This is a patch release with two accepted changes already on `dev` and `main`: one deduplicates dialogue recovery and keeps the `$dict` body envelope, the other makes operational logging require an explicit absolute `PROXY_LOG` path. No source outside the release version files changed.

## Goals / Non-Goals

**Goals:**

- Publish the two accepted changes as `0.3.4` with signed packages, a GitHub release, a Homebrew formula and a host-service upgrade.

**Non-Goals:**

- Further code changes, new capabilities or documentation beyond the version references.

**Survey.** No new module or capability is created; the change edits the existing version files and changelog.

## Decisions

**Version sources.** `VERSION` and `rust/Cargo.toml` `[workspace.package]` become `0.3.4`; the six `openai-responses-proxy-rust-*` entries in `rust/Cargo.lock` follow; the third-party `want` package stays at its published version. `docs/architecture/distribution.md` names the `v0.3.4` packages.

**Changelog.** Add `## [0.3.4] - 2026-12-30` under Changed with one bullet per shipped change.

## Risks / Trade-offs

- None beyond the normal release path: the host service upgrade can roll back to 0.3.3 if the new release does not serve.
