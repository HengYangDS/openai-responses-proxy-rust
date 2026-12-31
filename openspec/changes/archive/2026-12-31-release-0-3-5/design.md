# Design

## Context

The release change only moves version strings and release documentation; the shipped code is the accepted head `22cd2a0`.

## Goals / Non-Goals

**Goals:**

- Make the workspace and changelog report `0.3.5` with the shipped changes, and the distribution page name the `v0.3.5` packages.

**Non-Goals:**

- Code changes beyond the version bump.

## Decisions

Bump `VERSION`, `[workspace.package].version` and the six workspace package versions in `Cargo.lock`; add the `0.3.5` changelog section above the empty Unreleased section, grouping reliability, observability, packaging and API changes under Changed and Fixed; rename `v0.3.4` to `v0.3.5` and the `0.3.4` package names to `0.3.5` in the distribution page.

## Risks / Trade-offs

- The hardened `release-package` script guards (clean tree, tag match, signing) run for the first time on this real tag; a failure would leave the tag without assets until rerun.
- Packages are still built on this host only; the Linux package via Docker is unverified on a real Linux host.
