# Design

## Context

The repository is a fresh ETHOS formation with a `VERSION` file, mise tasks for ETHOS formatting, and OpenSpec. The source product in `~/projects/openai-responses-proxy` is a Python 3.14 package whose modules are `cli`, `lifecycle`, `serving`, `relay`, `protocol`, and `runtime`, with root-level `product_identity`, `errors`, and `json_value`. Its dependency direction is `cli -> lifecycle -> serving -> relay -> protocol`, with `runtime` below them. The rewrite ports units one at a time through rust-anything, so the scaffold needs only the workspace, the identity, and the gates.

## Goals / Non-Goals

**Goals:**

- A Cargo workspace that mirrors the source module boundaries and compiles with no external crates at the scaffold stage.
- A binary whose identity and public command list come from one place.
- ETHOS proof gates that run the Rust checks through the locked mise toolchain.

**Non-Goals:**

- Porting any behavior, route, command implementation, or lifecycle logic; those arrive unit by unit in later changes.
- Replacing the Python release, CI, or packaging tooling in this change.
- Choosing HTTP, TLS, JSON, CLI, or process dependencies before the first port unit needs them.

## Decisions

- **The workspace lives under `rust/`.** The ETHOS repository paradigm admits at the repository root only the manifests of its declared ecosystem modules, which do not include Cargo; a non-dot product directory is product-owned, so `rust/Cargo.toml` and `rust/crates/` pass `ethos lane prewrite` and match the `rust/` layout rust-anything uses. Alternative: a root `Cargo.toml` is refused by the paradigm (`repository_paradigm_root_catalog:Cargo.toml`).
- **Crates follow the source dependency direction.** `crates/runtime` owns shared primitives and product identity; `crates/protocol` owns protocol shapes; `crates/relay` depends on `protocol` and `runtime`; `crates/serving` depends on `relay` and `runtime`; `crates/lifecycle` depends on `serving` and `runtime`; `crates/cli` depends on `lifecycle`, `serving`, and `runtime` and builds the `openai-responses-proxy` binary. Cargo metadata then carries the port order and dependency direction instead of a separate convention document.
- **Workspace package metadata is shared.** `[workspace.package]` sets version, edition, and license once; member crates inherit them, and the version equals the repository `VERSION` file.
- **No external crates yet.** The scaffold uses only the standard library, so `Cargo.lock` adds no supply surface; a dependency enters with the unit that needs it.
- **One Rust toolchain owner.** The host already runs Homebrew Cargo 1.100.1, so the workspace declares `edition = "2024"` and `rust-version = "1.100"` instead of installing a second Rust through mise. The gates call `cargo` directly from the repository root: `rust-format` runs `cargo fmt --manifest-path rust/Cargo.toml --all --check`; `rust-lint` runs `cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets --locked -- -D warnings`; `rust-test` runs `cargo test --manifest-path rust/Cargo.toml --workspace --locked`. All three are profile-native proof gates listed in `code_correctness_gates`. They carry no `code_correctness_map`: ETHOS 0.2.0-beta.17 recognizes code subjects and native quality providers only for Python, Go, and JavaScript (`.rs` is not a code-subject suffix, and `provider.code-static` and `provider.code-behavior` cover only those languages), so an axis map would create obligations that no ETHOS verifier can prove. Alternative: ETHOS's native code-quality providers cover Python, Go, and JavaScript but not Rust, so plain commands are the supported form here.

## Risks / Trade-offs

- **The host Cargo is not pinned by the repository** → `rust-version = "1.100"` refuses older compilers; a future CI image installs its own stable Rust and the gates run unchanged.
- **Rust gates are plain commands without native report parsers** → They still produce exit codes and ETHOS proof evidence; structured reports can be added when a port unit needs them.
- **The scaffold binary handles only `--version` and `--help`** → The spec states that boundary; command behavior is out of scope until ported.
