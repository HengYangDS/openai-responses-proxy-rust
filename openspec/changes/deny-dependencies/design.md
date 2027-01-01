# Design

## Context

The workspace pins Rust 1.100.1 and ETHOS 0.3.0-beta.3 through mise and runs `cargo fetch --locked` before the offline proof. Nothing checks dependency advisories, licenses, duplicates, wildcard path requirements or sources. Two platforms are released: `macos-arm64` and `linux-x86_64`.

## Goals / Non-Goals

**Goals:**

- Fail CI when a runtime or build dependency has a known vulnerability, a disallowed license, a duplicate version, a non-path wildcard requirement or a non-crates.io source.
- Keep the policy explicit and limited to the supported targets.

**Non-Goals:**

- Replacing the offline ETHOS proof gates or local `cargo` checks.
- Changing the dependency graph; the existing graph already satisfies the policy.
- Checking dev-dependencies (`proptest` and its tree): cargo-deny 0.22 keeps them out of the checked graph even with `--workspace` or `--all-features`, and exposes no option to include them.

**Survey.** `tool-survey "dependency license advisory ban policy with cargo-deny"` found no installed skill or CLI that covers dependency policy; `mise` registry maps `cargo-deny` to `aqua:EmbarkStudios/cargo-deny`, and 0.22.3 installed and ran on this host.

## Decisions

`rust/deny.toml` uses `[graph] targets` for the two supported targets. `advisories` denies yanked crates; `licenses` allows exactly the ten licenses the filtered graph carries (Apache-2.0, BSD-3-Clause, CC0-1.0, CDLA-Permissive-2.0, ISC, MIT, MIT-0, Unicode-3.0, Unlicense, Zlib); `bans` denies multiple versions and wildcards but sets `allow-wildcard-paths = true` for internal path dependencies; `sources` denies unknown registries and git sources and allows the crates.io index.

The supply check runs `cargo deny --manifest-path rust/Cargo.toml --config rust/deny.toml check` from the repository root with an explicit `--config`. It runs after `cargo fetch --locked`, so dependency metadata is available, and before the offline proof.

## Risks / Trade-offs

- `cargo deny check advisories` clones the RustSec advisory database at runtime; CI needs network access for that step, and a new advisory can fail CI without a code change.
- A newly added dependency with a different license fails the license check until the allow list is deliberately extended.
- `allow-wildcard-paths` is needed because internal workspace dependencies omit version requirements; external wildcard requirements stay denied.
- Dev-dependencies are not checked by this gate; a dev-only advisory or disallowed license needs a separate check if that coverage is required.
