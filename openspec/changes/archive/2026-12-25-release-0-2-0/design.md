# Design

## Context

The `v0.1.0` release published two platform packages with a signed `SHA256SUMS`, manifests, and an `allowed-signers` trust anchor. Since then `dev` has accumulated the native installation and lifecycle feature and several fixes and cleanups. The workspace version and `VERSION` both read `0.1.0`, and the Unreleased changelog section holds the changes.

## Goals / Non-Goals

**Goals:**

- Bump the product version to `0.2.0` in `VERSION`, the Cargo workspace, and the lockfile.
- Record the release in the changelog and distribution page.
- Produce and publish signed `macos-arm64` and `linux-x86_64` packages for `v0.2.0`.

**Non-Goals:**

- Changing runtime behavior or adding features.
- Changing the release asset layout or the signing namespace.

## Decisions

- Choose `0.2.0`: the release adds the native installation and lifecycle feature, which is a minor change under Semantic Versioning before `1.0.0`.
- Keep the release asset layout and trust anchor from `v0.1.0`; the packaging task and install admission already define them.
- Tag the accepted head after closeout so the tag and the published `dev`/`main` heads match.

## Risks / Trade-offs

The Linux package is built in an x86_64 container with the locked Rust toolchain; the build must succeed with the pinned image before the tag is published. Release tags are immutable once pushed.
