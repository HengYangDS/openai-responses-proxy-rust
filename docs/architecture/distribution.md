---
subject: openai-responses-proxy-rust:architecture-distribution
role: explanation
state: canonical
relations:
  part_of: README.md
---

# Distribution

Release `v0.1.0` publishes two platform packages: `openai-responses-proxy-rust-0.1.0-macos-arm64.tar.gz` and `openai-responses-proxy-rust-0.1.0-linux-x86_64.tar.gz`. Each archive contains a top-level directory named after the archive stem, `bin/openai-responses-proxy-rust`, and `LICENSE`.

Beside each archive the release carries `openai-responses-proxy-rust-<platform>.manifest.json` with the product, version, platform, archive SHA-256, and relative file digests; `SHA256SUMS` covers the archives and manifests; `SHA256SUMS.sig` is the SSH signature of `SHA256SUMS` in the `openai-responses-proxy-rust-release` namespace; and `allowed-signers` is the trust anchor for that signature. The release process is documented in [Governance](../governance/release-and-change.md).
