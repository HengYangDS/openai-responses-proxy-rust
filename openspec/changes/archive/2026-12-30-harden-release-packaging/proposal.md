# Proposal

## Why

The committee found the build and release chain unpinned and partly non-reproducible: no `rust-toolchain.toml` (macOS used 1.101.0, the Linux container 1.100.1 and CI the runner default), no `[profile.release]` (unstripped binaries, default 16 codegen units), missing Cargo metadata and `publish = false`, unused `serde_json` features and implicit `rustls` defaults, and a release script that does not refuse a dirty tree, a head that is not the `v$VERSION` tag, or silent unsigned output; tar headers carry the builder's uid/gid/name and binaries embed absolute build paths. The compatibility reference also lacks the Linux GLIBC floor.

## What Changes

- Pin Rust `1.100.1` in the mise tool supply (`.config/mise/config.toml` and `mise.lock`), the repository's locked tool mechanism; ETHOS's root-file paradigm refuses a root `rust-toolchain.toml`.
- Add `[profile.release]` (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, panic unchanged).
- Add workspace `description`, `repository` and `publish = false`, inherited by every crate.
- Remove `serde_json` `unbounded_depth`; declare `rustls` with `default-features = false` and its current feature set explicitly.
- Release script: refuse a dirty tree or a HEAD that is not `v$VERSION`; refuse `NO_SIGN=1` unless `ALLOW_UNSIGNED=1`; build with `--remap-path-prefix`; write fixed tar uid/gid/uname/gname on bsdtar and `--owner/--group/--numeric-owner` on GNU tar.
- Document the GLIBC 2.34 floor for the Linux package and the macOS 11 deployment target, and point the README toolchain line at the mise tool supply.

## Capabilities

### New Capabilities

None; `skip_specs: true` records release-hardening changes with no product capability change.

### Modified Capabilities

None.

## Impact

- `.config/mise/config.toml`, `.config/mise/mise.lock`, `rust/Cargo.toml`, the six crate manifests, `README.md`, `docs/reference/compatibility.md`.
- Release binaries will be stripped and path-remapped; the next package build must run on the `v$VERSION` tag with a clean tree.
