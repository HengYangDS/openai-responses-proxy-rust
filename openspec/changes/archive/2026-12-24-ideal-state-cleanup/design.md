# Design

## Context

The rewrite grew from the rust-anything whole-app workflow, which wrote per-unit decision, glossary, handoff, map, obligation, and recorded-case files under `rust/`, wired into `[workspace.metadata.rust-anything]` and `.ethos/profile.toml`. Each ported function also kept `Port of ... (file.py:line)` comments. `rust/crates/relay/src/relay/settings.rs` declares its own default constants and state-path logic while `rust/crates/runtime/src/config.rs` already owns and validates them; the relay never applies the settings loaded from the validated runtime configuration. `posix_join` exists in both `runtime::config` and `lifecycle::runtime_spec`, and `utf16_units_to_points`/`py_str_points`/`DictRef` exist in both `protocol::pyval` and `replay::pyval`.

## Goals / Non-Goals

**Goals:**

- One owner for runtime configuration values and paths; the relay consumes them.
- No migration scaffolding, port-provenance comments, or duplicated helper implementations remain.
- Durable decisions stay in `docs/decisions/` with their references intact.

**Non-Goals:**

- Changing the wire contract or the public CLI.
- Rewriting the recorded-case test harness or archived OpenSpec Changes.

## Decisions

- **Relay settings:** `relay::settings` stores `runtime::config::Settings` loaded from the configured source at `configure`. Accessors return current values; the constants `LARGE_REQUEST_BYTES` and `LOCAL_CLIENT_REFUSAL_LOG_SECONDS` stay because they are relay policy, not runtime configuration.
- **Decision migration:** ADR-030 becomes DR-0002 and ADR-031 becomes DR-0003 with the DR-0001 front-matter order; historical ADR-001..029 remain in Git history.
- **Helper ownership:** `runtime::config::posix_join` is public and used by `runtime_spec`; `protocol::pyval` reuses `replay::pyval` for `DictRef`, `as_dict`, and `py_str_points`. The two one-line identity `install_error` helpers are left as they are because their callers deliberately return unprefixed wording; changing them would alter error text.
- **Port comments:** delete `Port of ...` doc lines and `(file.py:line)` provenance markers; keep comments that explain behavior.

## Risks / Trade-offs

- Removing `[workspace.metadata.rust-anything]` and the ETHOS identifier source together avoids a dangling identifier source; the layout gate proves the required docs still exist.
- Applying configured relay settings changes behavior when a user sets a non-default value; defaults stay identical.
- Mechanically deleting port comments could remove a comment that explains a non-obvious rule; only comments whose text is provenance are removed and the full test suite and layout gate run after.
