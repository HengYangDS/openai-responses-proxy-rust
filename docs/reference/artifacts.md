---
subject: openai-responses-proxy-rust:reference-artifacts
role: reference
state: canonical
relations:
  part_of: README.md
---

# Release Artifacts

A release version `X.Y.Z` publishes for each supported platform `P`:

| Asset                                         | Content                                                                                                                                   |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `openai-responses-proxy-rust-X.Y.Z-P.tar.gz`  | Top-level directory `openai-responses-proxy-rust-X.Y.Z-P/` with `bin/openai-responses-proxy-rust` and `LICENSE`.                          |
| `openai-responses-proxy-rust-P.manifest.json` | JSON object with `schema_version`, `product`, `version`, `platform`, `archive`, `archive_sha256`, and `files` (relative path to SHA-256). |
| `SHA256SUMS`                                  | SHA-256 lines for each archive and manifest.                                                                                              |
| `SHA256SUMS.sig`                              | OpenSSH signature of `SHA256SUMS` in the `openai-responses-proxy-rust-release` namespace.                                                 |
| `allowed-signers`                             | Trust anchor for the release signature; principal `openai-responses-proxy-rust-release`.                                                  |

Supported platforms are `macos-arm64` and `linux-x86_64`. Archive paths are relative to the archive root and use forward slashes.
