# Design

## Context

`v0.2.0` published two platform packages with a signed `SHA256SUMS`, manifests, and an `allowed-signers` trust anchor. Since then `dev` has advanced through the five architecture-review changes and a series of correctness and documentation cleanups listed under Unreleased. The workspace version and `VERSION` both still read `0.2.0`, and the Unreleased changelog section holds the changes.

## Goals / Non-Goals

**Goals:**

- Bump the product version to `0.3.0` in `VERSION`, the Cargo workspace, and the lockfile.
- Record the release in the changelog and distribution page.
- Produce and publish signed `macos-arm64` and `linux-x86_64` packages for `v0.3.0`.

**Non-Goals:**

- Changing runtime behavior or adding features.
- Changing the release asset layout or the signing namespace.

## Decisions

- Choose `0.3.0`: since `0.2.0` the release adds the architecture-review changes (including the provider-bound degradation repair) and the error, lint and documentation cleanups, a minor change under Semantic Versioning before `1.0.0`.
- Keep the release asset layout and trust anchor from `v0.2.0`; the packaging task and install admission already define them.
- Tag the accepted head after closeout so the tag and the published `dev` and `main` heads match.

## Risks / Trade-offs

The Linux package is built for x86_64 in a container with the locked Rust toolchain; the build must succeed before the tag is published. Release tags are immutable once pushed.
