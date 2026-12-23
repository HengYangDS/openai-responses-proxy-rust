# Proposal

## Why

The first standalone Rust release inherited the Python product's name (`openai-responses-proxy`)
and version (`8.0.11`) only to satisfy recorded compatibility cases. That makes the independent
product indistinguishable from the Python service, duplicates the Python release line, and passes
ETHOS gates with no `docs/` home and no physical-layout rule. The owner asked to correct the
product identity, add the strong-paradigm documentation structure, make the Rust layout explicit,
and complete platform binary packaging, install verification, and download/install documentation.

## What Changes

- **BREAKING** Rename the product slug, executable, display name, environment prefix, service id,
  and release namespace to `openai-responses-proxy-rust`. The new product starts at version
  `0.1.0`.
- Update recorded CLI application cases, current documentation, and ADRs for the new identity and
  version; preserve the historical ADR entries that recorded the earlier alignment.
- Add the `docs/` documentation home with role homes, required front matter, and the core product,
  architecture, governance, decision, guide, and reference pages.
- Declare the documentation root in `.ethos/profile.toml` and add a Rust physical-layout gate that
  checks the workspace crates, root entry files, and required documentation structure.
- Add release packaging for `macos-arm64` and `linux-x86_64`: release binaries, deterministic
  tarballs, manifests, `SHA256SUMS`, and a signed checksum inventory with an allowed-signers trust
  anchor.
- Verify both packages by checksum/signature inspection, extraction, and running the extracted
  binaries (native macOS and x86_64 container for Linux).
- Replace the initial GitHub release with `v0.1.0` and withdraw the misnamed `v8.0.11` tag/release.

Out of scope: implementing the full native install/launchd/systemd transaction command; this
release verifies a downloadable binary package and documents the verified manual installation and
the native installer's current boundary.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this is a product-identity, documentation, layout, and
release-tooling change over the existing pure-Rust product behavior.

### Modified Capabilities

None.

## Impact

- Product identity constants, CLI binary name, environment variables, service/release names, and
  recorded app cases.
- `docs/`, `.ethos/profile.toml`, `.ethos/release.toml`, and release packaging artifacts.
- `CHANGELOG.md`, `README.md`, `CONTRIBUTING.md`, ADRs, and OpenSpec change artifacts.
