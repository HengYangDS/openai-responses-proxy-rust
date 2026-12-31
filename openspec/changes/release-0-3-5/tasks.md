# Tasks

- [x] 1.1 Bump `VERSION`, the Cargo workspace version, and the lockfile to `0.3.5`.
- [x] 1.2 Add the `0.3.5` changelog entry and update the distribution page.
- [ ] 1.3 Run format, lint, the test suite, and the full Proof gates.

## Workflow follow-up

- Tag the release commit `v0.3.5`, build and sign both platform packages, and publish the GitHub release with all 7 assets.
- Update the Homebrew tap formula to 0.3.5, push and audit it, upgrade the host service from the published kit, and run the loopback smoke.
