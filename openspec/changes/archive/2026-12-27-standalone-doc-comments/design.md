# Design

## Context

The Rust product was ported from another implementation, and a few comments still refer to that implementation as "the source". These are documentation-only lines in `protocol` plus one README sentence. They carry no behavior, but they send a reader looking for an artifact that is not part of this product.

## Goals / Non-Goals

**Goals:**

- Every rewritten comment describes the function's current behavior using only the product's own terms.
- No production code or signature changes; the only test edit renames `reject_uses_the_source_error_class`, and the documentation builds with `-D warnings`.

**Non-Goals:**

- Editing historical records (`CHANGELOG.md`, `docs/decisions/`) that legitimately describe earlier products or migrations.
- Documenting every parameter across the crate; only the stale source references are in scope.

## Decisions

**Protocol comments.** Replace `defaults to ... in the source` with what the parameter means here: `error_payload` omits `reason` and `attempts` when they are `None`; `compact_request` and `recover_dialogue` derive `input_dependencies` and `prompt_cache_key_removed` from the request when passed `None`; `project_input_content` and `project_assistant_text` take a nonzero `root_ciphertext` when the enclosing item carries `encrypted_content`; `project_input`'s `degrade_encrypted_agents` degrades encrypted agent messages to a portable assistant message. Replace the `content` module's source-error wording with "every rejected structure returns" and "returns the same projection error for any reason".

**Other comments.** Remove the `// verbatim from protocol/replay/input.encoded` comment in `replay/input.rs`, rename the `reject` test to `reject_uses_the_projection_error_class`, replace `content::reject_exported`'s doc with the error it returns, and make `relay_stream`'s module doc state the relay behavior without a source module path.

**README.** Change "follows the source product's dependency direction" to state the workspace's one dependency direction directly.

## Risks / Trade-offs

- Comments are not compiled into behavior; a wording that drifts from the code is caught by review, not tests.
- Historical documents keep their references to the earlier implementation on purpose.
