---
subject: openai-responses-proxy-rust:architecture-distribution
role: explanation
state: canonical
relations:
  part_of: README.md
---

# Distribution

Release `v0.3.6` publishes two platform packages: `openai-responses-proxy-rust-0.3.6-macos-arm64.tar.gz` and `openai-responses-proxy-rust-0.3.6-linux-x86_64.tar.gz`. Each archive contains a top-level directory named after the archive stem, `bin/openai-responses-proxy-rust`, and `LICENSE`.

Beside each archive the release carries `openai-responses-proxy-rust-<platform>.manifest.json` with the product, version, platform, archive SHA-256, and relative file digests, and one CycloneDX SBOM `openai-responses-proxy-rust-<version>-sbom.cdx.json` built from `rust/Cargo.lock`; `SHA256SUMS` covers the archives, manifests, and SBOM; `SHA256SUMS.sig` is the SSH signature of `SHA256SUMS` in the `openai-responses-proxy-rust-release` namespace; and `allowed-signers` is the trust anchor for that signature. The release process is documented in [Governance](../governance/release-and-change.md).

The Homebrew tap `HengYangDS/homebrew-tap` delivers the same release on `macos-arm64` and `linux-x86_64` through `Formula/openai-responses-proxy-rust.rb`. The formula installs the CLI and stages the signed release kit under `libexec/release/`; it does not rebuild or re-sign the artifacts and does not register the service. Activation remains the product's `install` command, documented in the [install guide](../guides/install.md).
