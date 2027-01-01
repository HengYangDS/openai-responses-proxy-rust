# Tasks

- [x] 1.1 Pin `cargo-about 0.9.3` in `.config/mise/config.toml` and regenerate `.config/mise/mise.lock` for both platforms.
- [x] 1.2 Add `rust/about.hbs` and `rust/about.toml` and verify offline generation from `rust/Cargo.toml` covers the locked third-party dependency graph without workspace crates.
- [x] 1.3 Generate `THIRD_PARTY_NOTICES` in the `release-package` task, copy it into each archive root, and add its digest to the platform manifest.
- [x] 1.4 Extend lifecycle archive admission to accept `THIRD_PARTY_NOTICES` beside `LICENSE`, require listed metadata files with mode `0644`, and add regression tests.
- [x] 1.5 Update the release, install, distribution and governance docs.
- [ ] 1.6 Verify format, tests, docs gate and independent review.
