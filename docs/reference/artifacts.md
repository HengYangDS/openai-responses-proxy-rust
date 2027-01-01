---
subject: openai-responses-proxy-rust:reference-artifacts
role: reference
state: canonical
relations:
  part_of: README.md
---

# Release Artifacts

A release version `X.Y.Z` publishes the following assets. Platform assets exist for each supported platform `P`; the SBOM exists once per release:

| Asset                                             | Content                                                                                                                                   |
| ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `openai-responses-proxy-rust-X.Y.Z-P.tar.gz`      | Top-level directory `openai-responses-proxy-rust-X.Y.Z-P/` with `bin/openai-responses-proxy-rust` and `LICENSE`.                          |
| `openai-responses-proxy-rust-P.manifest.json`     | JSON object with `schema_version`, `product`, `version`, `platform`, `archive`, `archive_sha256`, and `files` (relative path to SHA-256). |
| `openai-responses-proxy-rust-X.Y.Z-sbom.cdx.json` | CycloneDX JSON software bill of materials of the locked Cargo dependencies.                                                               |
| `SHA256SUMS`                                      | SHA-256 lines for each archive, manifest, and SBOM.                                                                                       |
| `SHA256SUMS.sig`                                  | OpenSSH signature of `SHA256SUMS` in the `openai-responses-proxy-rust-release` namespace.                                                 |
| `allowed-signers`                                 | Trust anchor for the release signature; principal `openai-responses-proxy-rust-release`.                                                  |

Supported platforms are `macos-arm64` and `linux-x86_64`. Archive paths are relative to the
archive root and use forward slashes.

## Installation admission

`install` admits an asset only when:

- The archive name is `openai-responses-proxy-rust-X.Y.Z-<platform>.tar.gz` and the platform is the
  running host's released platform.
- `SHA256SUMS.sig` verifies against the trust anchor with exactly one principal in the
  `openai-responses-proxy-rust-release` namespace.
- The signed checksums match the archive and manifest bytes, and the manifest agrees on product,
  version, platform, archive name, and archive digest.
- The archive contains only regular files declared by the manifest, under the single release
  root. The executable is `bin/openai-responses-proxy-rust` mode `0755`; other files are `0644`;
  every digest matches. Directory members are ignored; links and other member types are refused.

The admitted bytes become one immutable payload generation with a manifest, release receipt, and
runtime configuration. The receipt records the verification scope, archive, checksum-manifest and
trust-anchor digests, serving files, serving payload digest, and payload entries.
