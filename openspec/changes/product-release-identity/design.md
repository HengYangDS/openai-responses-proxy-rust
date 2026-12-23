# Design

## Context

See [proposal.md](proposal.md). The Rust workspace already has six semantic crates with a one-way
dependency graph and recorded behavior cases. ETHOS 0.2.0-beta.18 treats documentation pages as a
registry over the declared `docs/` root; it does not require that root to exist, and its
`module-layout` rule covers Python rather than Rust. The release must therefore declare and prove
its own baseline instead of relying on an implicit default.

## Goals / Non-Goals

**Goals:**

- One canonical product identity: `openai-responses-proxy-rust`, version `0.1.0`.
- A mechanically checked documentation home and Rust workspace layout.
- Reproducible two-platform release artifacts with checksums and SSH signature.
- Real execution evidence from extracted packages on both target platforms.

**Non-Goals:**

- Full native service installation/reload/rollback transaction implementation.
- Cross-platform Windows support.
- Changing the Responses wire contract or runtime protocol semantics.

## Decisions

- **Product identity is derived from one slug.** `identity::PRODUCT_SLUG` is the source for command,
  environment prefix, service id, and release namespace; the binary name and current docs repeat
  it. A Rust architecture test asserts the derivation and the closed crate set.
- **Rust layout is a first-class gate.** Extend `rust/crates/cli/tests/architecture.rs` to check the
  closed six-crate workspace, allowed dependency direction, the root entry files, the docs homes,
  and the required docs pages. Add a `rust-layout` gate to `.ethos/profile.toml` so the rule is
  enforced by proof, not only by convention.
- **Docs are a registry, not a loose directory.** Add `docs/README.md` plus role-homed pages with
  the ETHOS document metadata (`subject`, `role`, `state`, `relations`) and declare
  `[roots] docs = "docs"`. The docs-registry proof gate validates every tracked page.
- **Packaging is deterministic and verifiable.** The release script builds `--release --locked`,
  strips/signs only as configured by the toolchain, packages a single archive root per platform,
  writes the product manifest with relative file hashes, writes `SHA256SUMS`, signs the checksum
  file with the repository release namespace, and writes an `allowed-signers` trust anchor. The
  Linux build uses an x86_64 container to avoid host-only binaries.
- **Version correction is deliberate.** The initial `v8.0.11` release is withdrawn and replaced by
  `v0.1.0`; the changelog records both the correction and the standalone product scope.

## Risks / Trade-offs

- Renaming environment variables changes configuration for any early user; the product is a new
  standalone release with no established external users, and the rename is recorded as breaking.
- Linux binaries built under emulation must be executed and inspected for architecture and dynamic
  linkage; the verification task checks both `file`/ELF metadata and runtime `--version`/`--help`.
- The native install command remains a declared boundary; documentation states manual unpack/run
  verification and does not claim service installation works.

## Migration Plan

1. Apply identity/version changes and update cases/tests.
2. Add docs, layout gate, and packaging script.
3. Build/verify artifacts locally, run Proof, land/closeout.
4. Withdraw `v8.0.11` and publish `v0.1.0` with its release assets and notes.

Rollback is Git: revert the change on `dev`/`main`; release tags are immutable and handled through
the release workflow.

## Tool Survey

`tool-survey "Rust release binary packaging layout verification scripts"` found no installed
Skill or maintained CLI that packages a Rust workspace into the repository's release archive,
manifest, checksum, and SSH-signature layout. The repository therefore owns a small
`mise run release-package` task over native tools: Cargo builds the locked release
binary, the platform tar/gzip creates the archive, shasum/sha256sum computes the inventory, and
ssh-keygen signs and verifies it. The task is release glue only; it carries no product runtime
logic and its inputs are the exact repository head, `VERSION`, `LICENSE`, and an explicit signing
key.
