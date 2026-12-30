# Design

## Context

The release task builds the host platform with `cargo build --release --locked` and the Linux platform in `rust:1.100.1-bookworm`, then packs with `tar --format ustar`, `gzip -n` and fixed mtimes. Nothing ties the compiler version to a file, and the script trusts its caller.

## Goals / Non-Goals

**Goals:**

- One declared toolchain for CI, host and container builds.
- Deterministic archive metadata and path-free binaries.
- Fail-closed release script and complete package metadata.

**Non-Goals:**

- Pinning the Docker image by digest (needs a registry lookup and is recorded as a follow-up), macOS Developer ID signing, SBOM/notices generation (supply-chain change).

**Survey.** No new module or capability is created; the change edits existing manifests, lockfile, script and docs.

## Decisions

**Toolchain.** Rust `1.100.1` joins the mise `[tools]` table with `components = ["rustfmt", "clippy"]`; the lockfile pins the version and components for `linux-x64` and `macos-arm64` without an artifact checksum (rustup verifies its own manifest), so `mise install --locked` supplies the compiler and its check components to CI, the host build and the Linux container. Verified locally: after removing `rustfmt`, `mise install --locked` reinstalled it. A root `rust-toolchain.toml` is refused by the ETHOS root-file paradigm (`repository_paradigm_root_catalog`). `rust-version = "1.100"` stays the MSRV floor.

**Profile and metadata.** `[profile.release]` uses thin LTO, one codegen unit and symbol stripping. Workspace package metadata carries description, repository and `publish = false`; every crate inherits them.

**Features.** `serde_json` keeps `preserve_order` and `float_roundtrip`; `unbounded_depth` is removed because no code calls `disable_recursion_limit`. `rustls` lists `aws_lc_rs`, `logging`, `prefer-post-quantum`, `std` and `tls12` explicitly, matching its previous defaults so a future default change cannot enter silently.

**Release guards.** The task checks `git status --porcelain` is empty and `git rev-parse v$VERSION^{commit}` equals HEAD before building. `NO_SIGN=1` is refused unless `ALLOW_UNSIGNED=1`. Builds set `RUSTFLAGS` with `--remap-path-prefix` for the repository and home directory. Tar picks fixed ownership flags by tar implementation: `--uid 0 --gid 0 --uname root --gname wheel` for bsdtar, `--owner=0 --group=0 --numeric-owner` for GNU tar.

## Risks / Trade-offs

- `--remap-path-prefix` changes the embedded build path and therefore every archive hash; the manifest and signature are generated after the build, so this is internal. A clean-tree check rejects running the task with uncommitted edits, including deliberate local packaging experiments unless they are committed or run outside the task.
- Removing `unbounded_depth` leaves the protocol parser's own depth limit as the only one; it was never disabled.
