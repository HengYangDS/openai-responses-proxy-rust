# Design

## Context

`release-package` in `.config/mise/config.toml` builds the two platform archives, writes one platform manifest per archive, and lists archive and manifest digests in `SHA256SUMS`, which is signed with OpenSSH and verified before the release. `artifact::admit` checks only the archive and manifest entries of `SHA256SUMS`; extra entries do not affect installation.

## Goals / Non-Goals

**Goals:**

- Publish a machine-readable SBOM of the locked Cargo dependencies beside each release, covered by the signed checksum manifest.

**Non-Goals:**

- Scanning built binaries instead of the lockfile, or producing per-platform SBOMs.
- Changing `install` admission or the archive/manifest format.

**Survey.** `tool-survey "SBOM generation for cargo release with syft"` found no installed skill or CLI that generates an SBOM; the mise registry provides `syft` (`aqua:anchore/syft`) 1.58.0, which scans `rust/Cargo.lock` offline and emits CycloneDX JSON with 150 components on this host. `cyclonedx-cli` is also available but is a converter/validator rather than a cataloger.

## Decisions

`syft = "1.58.0"` is pinned in `.config/mise/config.toml` and locked for both platforms. At the end of `release-package`, before `SHA256SUMS` is built, the task runs:

`syft scan "$ROOT/rust/Cargo.lock" -o cyclonedx-json="$OUTPUT/$SBOM" --quiet --source-name "$PRODUCT" --source-version "$VERSION"`

with `SBOM="$PRODUCT-$VERSION-sbom.cdx.json"`. The checksum list includes the SBOM alongside the archives and manifests, and the existing signing and verification steps cover it. A single workspace SBOM describes the lockfile shared by both platform archives.

## Risks / Trade-offs

- Syft output can embed a serial number or timestamp, so rebuilding the same tag may produce a different SBOM hash; the release keeps the signed copy from the tagged run.
- The SBOM reflects `rust/Cargo.lock` (including crates for all targets in the lockfile) rather than only the running binary.
- `release-package` now depends on the pinned syft binary, which mise installs with the locked toolchain.
