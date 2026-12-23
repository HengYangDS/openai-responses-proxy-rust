# Tasks

## 1. Product identity and version

- [ ] 1.1 Rename the product identity to `openai-responses-proxy-rust`, set `VERSION` and workspace/CLI binary metadata to `0.1.0`, update current docs/cases, and verify workspace tests and app replay pass
- [ ] 1.2 Record the identity/version correction in `rust/DECISIONS.md`, `CHANGELOG.md`, and current handoff documentation, and verify `ethos status` has no new gaps

## 2. Strong-paradigm docs and layout

- [ ] 2.1 Add `docs/README.md` and role-home pages with valid front matter, declare `[roots] docs = "docs"`, and verify `ethos prove --gate docs-registry` passes with the page count reported
- [ ] 2.2 Extend the Rust architecture test into a `rust-layout` gate covering the closed crate set, dependency direction, root entry files, docs homes, and required pages; verify the gate passes through `ethos prove --gate rust-layout`

## 3. Packaging and install verification

- [ ] 3.1 Implement deterministic release packaging for `macos-arm64` and `linux-x86_64`, producing tarballs, manifests, `SHA256SUMS`, signature, and trust anchor under `build/artifacts/`; verify all four assets and signature verification pass
- [ ] 3.2 Extract and run both release archives: native macOS binary and x86_64 Linux binary in an x86_64 container; verify version/help and artifact architecture/checksum checks pass
- [ ] 3.3 Write download/install documentation in `docs/guides/install.md`, `docs/reference/artifacts.md`, and README links, including checksum/signature verification and the current native-install boundary; verify docs links and formatting gates pass

## 4. Integration and release

- [ ] 4.1 Run full repository Proof on the final head and land/closeout to `dev`/`main`; verify `ethos status` is pass
- [ ] 4.2 Withdraw the misnamed `v8.0.11` release/tag, create the signed `v0.1.0` release, publish `dev`/`main`/`v0.1.0`, and attach/upload both platform packages; verify remote refs, release assets, and checksums
