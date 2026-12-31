# Design

## Context

Twenty configuration environment variables exist. Each is named by its own `*_env()` function, repeated as a suffix string in `runtime_environment()`, and mapped again to a native runtime configuration JSON field in `runtime_spec::project()`. The public accessor functions are the only way callers name a key.

## Goals / Non-Goals

**Goals:**

- One declaration of every environment key and the configuration field it belongs to.
- `runtime_environment()` and the environment JSON projection are derived from that declaration, so they cannot omit or misname a key.

**Non-Goals:**

- Changing any environment variable name, default, range or the configuration file schema.
- Checking the markdown table in `docs/reference/configuration.md` against the code.

**Survey.** This is a mechanical consolidation of existing code within one crate's module; no new capability or dependency, so no external survey applies.

## Decisions

`ENVIRONMENT_KEYS: [(&str, &str, EnvironmentValue); 20]` in `runtime/src/config/environment.rs`, re-exported from `runtime::config`, lists `(field, suffix, source)`. The field is the name used by the native runtime configuration JSON for the fifteen validated settings (`proxy_log_max_bytes`, ...); the five derived values use `install_dir`, `log_dir`, `port`, `proxy_log` and `watchdog_log` and their `EnvironmentValue` variant says how `project()` computes them.

`environment_key(field)` looks the field up and returns the prefixed name. Unknown fields panic, because every caller passes a static literal; no user input reaches it.

`runtime_environment()` maps the table to prefixed names. `runtime_spec::project()` iterates the table and matches on the source value exhaustively, so renaming a table field is a compile error rather than a silent `"null"`. The schema field list that `runtime_spec::read()` validates is derived from the same table by excluding the two log-path entries, so the configuration JSON schema has one declaration too.

## Risks / Trade-offs

- The 20 public `*_env()` functions disappear. The workspace is the only consumer and every caller moves in this change; `environment_key` returns an owned `String` as they did.
- A mistyped field name in a caller now fails at the first call rather than at compile time. Callers are few and covered by existing tests that exercise each key's default and override.
