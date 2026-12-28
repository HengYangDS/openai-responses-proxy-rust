# Design

## Context

`v0.3.0` published two platform packages with a signed `SHA256SUMS`, manifests, and an `allowed-signers` trust anchor. After that release, the `exchange-recovery-state` change fixed the lost recovery state across `open_upstream` and its SSE accounting, and the fix is accepted on `dev` and `main` at commit `a700afe`. The release files still read `0.3.0`.

## Goals / Non-Goals

**Goals:**

- Bump the product version to `0.3.1` in `VERSION`, the Cargo workspace, and the lockfile.
- Record the patch release in the changelog and distribution page.
- Produce and publish signed `macos-arm64` and `linux-x86_64` packages for `v0.3.1`.

**Non-Goals:**

- Changing runtime behavior or adding features.
- Changing the release asset layout or the signing namespace.

## Decisions

- Choose `0.3.1`: the release carries one behavioural fix and no new capability, a patch change under Semantic Versioning.
- Keep the release asset layout and trust anchor from `v0.3.0`; the packaging task and install admission already define them.
- Tag the accepted head after closeout so the tag and the published `dev` and `main` heads match.

## Risks / Trade-offs

The Linux package is built for x86_64 in a container with the locked Rust toolchain; the build must succeed before the tag is published. Release tags are immutable once pushed.
