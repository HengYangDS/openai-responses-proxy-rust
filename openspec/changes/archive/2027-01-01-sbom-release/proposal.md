# Proposal

## Why

Release assets carry archives, manifests, checksums and a signature but no software bill of materials. Consumers cannot inspect the locked Cargo dependency set from the signed release; committee P1 lists an SBOM.

## What Changes

- Pin `syft 1.58.0` in `.config/mise/config.toml` and regenerate `.config/mise/mise.lock`.
- Extend the `release-package` mise task to scan `rust/Cargo.lock` with Syft and write `openai-responses-proxy-rust-X.Y.Z-sbom.cdx.json` into the release output directory, then include it in `SHA256SUMS` so the release signature covers it.
- Document the SBOM asset in `docs/reference/artifacts.md`, `docs/architecture/distribution.md`, `docs/governance/release-and-change.md` and `README.md`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `.config/mise/config.toml`, `.config/mise/mise.lock`, `docs/reference/artifacts.md`, `docs/architecture/distribution.md`, `docs/governance/release-and-change.md`, `README.md`.
- Release packaging gains one offline Syft scan of `rust/Cargo.lock` (about 150 components) and one signed file in each release asset set; `install` admission is unchanged because it still checks the archive and manifest entries in `SHA256SUMS`.
