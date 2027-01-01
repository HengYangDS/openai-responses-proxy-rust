# Design

## Context

The release change only moves version strings and release documentation; the shipped code is the accepted head when `v0.3.6` is tagged.

## Goals / Non-Goals

**Goals:**

- Make the workspace and changelog report `0.3.6` with the shipped fix, and the distribution page name the `v0.3.6` packages.

**Non-Goals:**

- Code changes beyond the version bump.

## Decisions

Bump `VERSION`, `[workspace.package].version` and the six workspace package versions in `Cargo.lock`; add the `0.3.6` changelog section above the empty Unreleased section with the listener signal handling under Changed and the admission header-name fix under Fixed; rename `v0.3.5` to `v0.3.6` and the `0.3.5` package names to `0.3.6` in the distribution page.

## Risks / Trade-offs

- The Linux package is built through Docker on this host and is unverified on a real Linux host.
