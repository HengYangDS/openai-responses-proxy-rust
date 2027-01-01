# Design

## Context

`.ethos/profile.toml` declares `rust-format`, `rust-lint`, `rust-test` and `rust-layout`. `RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path rust/Cargo.toml --locked --offline --no-deps --workspace` currently passes with no warnings in about 8 seconds.

## Goals / Non-Goals

**Goals:**

- Catch rustdoc errors and warnings across all workspace crates during Proof.

**Non-Goals:**

- Enabling the `missing_docs` lint or writing missing documentation for the 588 undocumented public items.
- Publishing a documentation site.

**Survey.** `tool-survey "rustdoc cargo doc warnings proof gate"` found no installed skill or CLI that adds a Rust documentation gate; the repository's native `cargo doc` is the tool.

## Decisions

The gate is a `static` subprocess gate with `tool_adapter = "repository-native"`, `network_policy = "offline"` and `writes_files = true` (cargo writes `rust/target/doc`), matching `rust-lint`. The Gate schema has no environment field, so the command is prefixed with `env RUSTDOCFLAGS=-D warnings`. It uses the same `--manifest-path rust/Cargo.toml` and `--locked` form as the other Cargo gates, plus `--workspace --no-deps`.

## Risks / Trade-offs

- Rustdoc diagnostics can change with the pinned Rust version; the mise pin keeps them stable until an intentional upgrade.
- Proof gains one short gate, which runs on every full Proof and in host CI.
