# Proposal

## Why

Platform archives carry only the binary and `LICENSE`, and the release SBOM lists components and license identifiers without their texts. Most dependency licenses (MIT, Apache-2.0, BSD) require the copyright notice and permission text to accompany a distributed binary. Committee P1 lists `THIRD_PARTY_NOTICES` in the release archive.

## What Changes

- Pin `cargo-about 0.9.3` in `.config/mise/config.toml` through the mise `github:` backend and regenerate `.config/mise/mise.lock`.
- Add a Handlebars template and `about.toml` under `rust/` that render each third-party crate in the locked dependency graph with its license identifier, crate name and version, and full license text.
- Extend the `release-package` mise task to generate `THIRD_PARTY_NOTICES` from `rust/Cargo.lock` offline and place it in each platform archive root beside `LICENSE`, listing its digest in the platform manifest.
- Extend lifecycle archive admission to accept `THIRD_PARTY_NOTICES` as the second non-serving root file beside `LICENSE`, require every manifest-listed file to be present with mode `0644` for metadata files, and add regression tests.
- Document the new archive member in `docs/reference/artifacts.md`, `docs/guides/install.md`, `docs/architecture/distribution.md`, `docs/governance/release-and-change.md` and `README.md`.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `.config/mise/config.toml`, `.config/mise/mise.lock`, `rust/about.hbs`, `rust/crates/lifecycle/src/lifecycle/artifact.rs`, lifecycle tests, and the release, install, distribution and governance docs.
- Each platform archive gains one text file; platform manifests gain one `files` entry. Install admission still accepts only `LICENSE`, `THIRD_PARTY_NOTICES` and runtime inventory files, and neither root file becomes a serving payload file.
