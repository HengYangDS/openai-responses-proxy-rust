# Design

## Context

`rust/Cargo.toml` sets `[workspace.lints.rust] unsafe_code = "forbid"` and every crate opts in with `[lints] workspace = true`. Clippy runs in CI as `cargo clippy --workspace --all-targets --locked -- -D warnings`, which enforces Clippy's default `all` group but leaves the policy out of the manifest. The Rust lint group `rust_2018_idioms` and the rustc lint `missing_debug_implementations` are not enabled.

## Goals / Non-Goals

**Goals:**

- One declarative lint policy in the workspace manifest that `cargo clippy`, editors and CI all read.
- Zero warnings under `rust_2018_idioms`, `missing_debug_implementations` and `clippy::all`.

**Non-Goals:**

- Enabling `clippy::pedantic` or `missing_docs`; their hundreds of findings are separate changes.
- Replacing `Result<T, String>` with a typed error; that is a separate transport change.
- Changing runtime behavior; every fix is a lint-only edit.

## Decisions

**Lint policy.** Add:

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
rust_2018_idioms = { level = "deny", priority = -1 }
unused_qualifications = "deny"
missing_debug_implementations = "deny"

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
```

`rust_2018_idioms` covers the elided-lifetime warnings; `unused_qualifications` is a separate rustc lint enabled beside it; `missing_debug_implementations` covers public types. Types that hold closures or trait objects get a manual `Debug` implementation that prints the field names without invoking the closure.

**Fixes.** Use `cargo clippy --fix` for the mechanical qualification and lifetime edits where it applies cleanly, then hand-edit `Debug` implementations. No behavior changes.

## Risks / Trade-offs

- New lints can flag future code earlier; that is the intent, and `#[expect(..., reason = "...")]` remains the escape hatch when a lint is wrong for one site.
- A manual `Debug` for a closure-holding type must not call the closure; it prints a placeholder.
