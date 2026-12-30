# Design

## Context

`command::path(home, environment)` returned `$HOME/.local/bin/<command>` unless the passed map held `XDG_BIN_HOME`. The only call site always passed `{}`, so the branch never ran; the install guide and configuration reference describe only `~/.local/bin/openai-responses-proxy-rust`.

## Goals / Non-Goals

**Goals:**

- Remove the unreachable `XDG_BIN_HOME` branch and its helpers.
- Keep the command path identical to today's behaviour.

**Non-Goals:**

- Adding any other command-path override.
- Changing installation layout, service paths or documentation (they already state `~/.local/bin`).

**Survey.** No new module or capability is created; the change deletes code in two existing lifecycle files. No tool survey is needed for a deletion.

## Decisions

**Fixed path helper.** `command::path(home: &str) -> PathBuf` returns `PathBuf::from(home).join(".local").join("bin").join(identity::COMMAND_NAME)` and no longer returns a `Result`, because it cannot fail. `context.rs` drops the `?`. `is_true` and `expand_user` have no remaining users and are removed.

**Tests.** The `path_uses_xdg_bin_home_only_when_absolute` test becomes a test of the fixed path for a normal home and a home with a trailing slash.

## Risks / Trade-offs

- Any caller that relied on `XDG_BIN_HOME` would lose an override, but no caller ever passed an environment, so no behaviour changes.
