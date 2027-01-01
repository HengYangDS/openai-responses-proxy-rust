---
subject: openai-responses-proxy-rust:governance-release-and-change
role: policy
state: canonical
relations:
  part_of: README.md
---

# Release and Change

The repository declares `main` and `dev` as protected branches and `v*` as protected release tags in `.ethos/release.toml`. `dev` is the accepted branch, `candidate/dev` is the candidate train, and `main` is the release branch; accepted closeout mirrors the accepted head to `main` under `mirror = "accepted_ff"`.

A change needs an OpenSpec Change, a passing `ethos lane prewrite`, the declared Proof gates (`rust-format`, `rust-lint`, `rust-test`, `rust-layout`, `rust-doc`, documentation, schema, prose, and OpenSpec checks), an accepted closeout, and a signed `vX.Y.Z` tag. The `VERSION` file and the Cargo workspace version must agree. Release packages, a CycloneDX SBOM of the locked Cargo dependencies, `THIRD_PARTY_NOTICES` inside each archive, checksums, and the signature are produced from the exact tagged head and uploaded to the GitHub Release.

The documentation home `docs/` is declared as the repository documentation root in `.ethos/profile.toml`; every page carries the required metadata. The `rust-layout` gate enforces the closed workspace crate set, one-way dependency direction, root entry documents, and the required docs pages.
