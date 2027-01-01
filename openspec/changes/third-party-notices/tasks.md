# Tasks

- [ ] 1.1 Pin `cargo-about 0.9.3` in `.config/mise/config.toml` and regenerate `.config/mise/mise.lock` for both platforms.
- [ ] 1.2 Add `rust/about.hbs` and verify offline generation from `rust/Cargo.toml` covers every locked third-party dependency.
- [ ] 1.3 Generate `THIRD_PARTY_NOTICES` in the `release-package` task, copy it into each archive root, and add its digest to the platform manifest.
- [ ] 1.4 Extend lifecycle archive admission to accept `THIRD_PARTY_NOTICES` beside `LICENSE` and add a regression test.
- [ ] 1.5 Update the release, install, distribution and governance docs.
- [ ] 1.6 Verify format, tests, docs gate and independent review.
