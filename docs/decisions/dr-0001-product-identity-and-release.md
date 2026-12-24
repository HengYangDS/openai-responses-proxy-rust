---
subject: openai-responses-proxy-rust:decision-0001-product-identity-and-release
role: decision
state: canonical
decision_id: DR-0001
decision_status: accepted
date: 2026-12-23
relations:
  part_of: README.md
---

# DR-0001: Use the Standalone Product Identity and Release Line

## Context

The first Rust build inherited the earlier product's `openai-responses-proxy` name and `8.0.11` version so recorded CLI cases would match. That made the independent product collide with the earlier service identifiers and duplicate a release line already published by the earlier repository.

## Decision

Use the standalone `openai-responses-proxy-rust` product identity for the executable, display name, environment prefix, service identifier, and release namespace, and start at version `0.1.0`. Withdraw the inherited `v8.0.11` release and publish `v0.1.0` with platform packages. Recorded CLI cases and current documentation follow the new identity.

## Alternatives Rejected

- **Keep the original name and version:** rejected because the product is an independent Rust release, not an in-place replacement of the earlier service.
- **Keep `8.0.11` as a compatibility version:** rejected because the Rust product has no continuous version history with the earlier line.

## Consequences and Boundary

Configuration uses `OPENAI_RESPONSES_PROXY_RUST_`; the earlier product's source stays in
`reference/` only. At the time of this decision the native service installer was a bounded implementation
boundary and package verification covered artifact integrity, extraction, and execution. DR-0002
later implemented the signed native installation transaction; that record supersedes this
boundary.

## Evidence and Revisit

The product identity is defined in `rust/crates/runtime/src/lib.rs`; the release assets and verification are recorded in the release evidence and `docs/guides/install.md`. Revisit if a supported migration from the earlier product becomes a requirement.
