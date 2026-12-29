# Design

## Context

`v0.3.1` published two platform packages with a signed `SHA256SUMS`, manifests, and an `allowed-signers` trust anchor. After that release, `relay-recovery-defects` fixed six defects in the relay recovery and streaming paths and is accepted on `dev` and `main` at commit `5c2fbd1`. The release files still read `0.3.1`.

## Goals / Non-Goals

**Goals:**

- Bump the product version to `0.3.2` in `VERSION`, the Cargo workspace, and the lockfile.
- Record the patch release in the changelog and distribution page.
- Produce and publish signed `macos-arm64` and `linux-x86_64` packages for `v0.3.2`.

**Non-Goals:**

- Changing runtime behavior or adding features.
- Changing the release asset layout or the signing namespace.

## Decisions

- Choose `0.3.2`: the release carries defect fixes and no new capability, a patch change under Semantic Versioning.
- Keep the release asset layout and trust anchor from `v0.3.1`; the packaging task and install admission already define them.
- Tag the accepted head after closeout so the tag and the published `dev` and `main` heads match.

## Risks / Trade-offs

The Linux package is built for x86_64 in a container with the locked Rust toolchain; the build must succeed before the tag is published. Release tags are immutable once pushed.
