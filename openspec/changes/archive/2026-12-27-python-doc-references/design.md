# Design

## Context

The Rust product was ported from a Python implementation, and several doc comments still describe functions by their Python counterparts or Python signatures. The behavior itself is already implemented in Rust and unchanged. The comments are the only stale part.

## Goals / Non-Goals

**Goals:**

- Every rewritten comment states the function's current behavior in the product's own terms.
- No code, signature or test behavior changes; `cargo doc` stays warning-free.

**Non-Goals:**

- Rewriting comments that describe product concepts rather than another language's API.
- Editing historical records (`CHANGELOG.md`, `docs/decisions/`).

## Decisions

**Rewrites.** Replace Python API names with the behavior they stood for: `urllib.parse` comments become URL parsing/validation rules; `json.dumps`/`json.loads` comments become JSON encoding and decoding rules; `os.path` comments become path normalization rules; `base64.b64decode` becomes strict base64 validation; Python-style default-argument signatures become prose about optional parameters. Keep exact behavioral details (ASCII escaping, line-ending set, UTF detection, IPv6 bracket validation, byte limits) in the new wording.

**Scope.** Cover every remaining comment in `rust/crates` that names a Python standard-library function or Python signature, so a follow-up grep finds none.

## Risks / Trade-offs

- Comments are not compiled into behavior; review checks that wording matches the code.
- A comment that keeps a Python function name in a historical context would still be visible; the goal is to remove such references from current code comments.
