# Design

## Context

Each library crate root currently exposes an alias for every dependency under a short module name, and internal code writes `crate::protocol::...` or `crate::runtime::...` against those aliases. One downstream file reaches `float_repr` through `serving::relay::protocol::protocol::encode`. `unreachable_pub` finds many `pub` items in private modules that only the crate itself can use.

## Goals / Non-Goals

**Goals:**

- One name for each dependency crate, matching its Cargo package name, with no re-export chain.
- No `pub` item that is unreachable outside its crate; the lint prevents new ones.

**Non-Goals:**

- Restructuring public module paths (`pub mod protocol`, `pub mod relay`, `pub mod serving`, `pub mod lifecycle`, `pub mod cli`) or adding a narrower crate-root facade; that changes consumers' import paths and is left for the P2 domain-model work.
- Adding `missing_docs`, `must_use` or `non_exhaustive` attributes; these are tracked separately because they require documenting or reviewing every public item.
- Changing behaviour.

**Survey.** Existing rustc lint and mechanical path edits; no dependency or module added.

## Decisions

Each façade `pub use` line in a crate root is deleted. Files that used `crate::<facade>::` are rewritten to the dependency's package-identifier name (`openai_responses_proxy_rust_protocol::...`, `openai_responses_proxy_rust_runtime::...`). `serving` and `lifecycle` gain a direct `openai-responses-proxy-rust-protocol` dependency for the `float_repr` call they previously reached through the relay re-export. `protocol` only depends on `runtime`, so these are downward edges; the closed dependency declaration in `rust/crates/cli/tests/architecture.rs` and the docs are updated to name them.

`unreachable_pub = "deny"` joins `[workspace.lints.rust]`. Every flagged item is changed from `pub` to `pub(crate)` at its declaration; integration tests and other crates already could not name those items.

## Risks / Trade-offs

- Downstream code that used `openai_responses_proxy_rust_relay::protocol::...` or another alias stops compiling; only files in this workspace did, and they are updated in the same change.
- `unreachable_pub` is deny-level, so adding a `pub` item in a private module now fails the build until it is `pub(crate)` or actually re-exported.
- Public module trees stay as wide as before, so items reachable through them keep their `pub`; the lint only removes unreachable items.
