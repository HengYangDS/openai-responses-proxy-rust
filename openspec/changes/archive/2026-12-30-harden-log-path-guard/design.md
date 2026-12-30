# Design

## Context

`settings` keeps a `Mutex<Settings>` initialised to built-in defaults, whose `proxy_log.path` is the home-based state directory. `operational_log::log` returned early only under `cfg!(test)`. Library tests in `serving` or `cli` compile the relay crate without `cfg(test)`.

## Goals / Non-Goals

**Goals:**

- Only write the operational log when the runtime configuration explicitly supplies `PROXY_LOG`.
- Keep production behaviour identical.

**Non-Goals:**

- Changing log rotation, redaction, stderr output, or log file formats.
- Adding a new configuration key.

**Survey.** No new module or capability is created; the change edits two existing relay files and adds a unit test there.

## Decisions

**Explicit log path.** `settings::SETTINGS` becomes `Mutex<Option<RelaySettings>>` where `RelaySettings` holds the parsed `Settings` and `proxy_log: Option<PathBuf>` recorded from an absolute `PROXY_LOG` entry in the source passed to `configure` (matching the runtime configuration's absolute-path rule). All other getters fall back to `defaults()` when unconfigured, as before. `proxy_log_path()` returns `Option<PathBuf>`: `Some` only when the source supplied `PROXY_LOG`. `proxy_log_max_bytes()` and `proxy_log_backup_count()` keep their signatures.

**Path boundary guard.** `operational_log::log` resolves `settings::proxy_log_path()` first and returns without writing or touching `LINE_APPEND` when it is `None`; the `cfg!(test)` guard is removed. `append_line` keeps its path, rotation and parent-directory logic unchanged.

**Test-only serialisation.** `settings` exposes `#[cfg(test)] pub(crate) static CONFIGURE_LOCK: Mutex<()>`; the settings test and the new operational-log test hold it so one test cannot reset the configuration during the other's write.

## Risks / Trade-offs

- A process that calls `configure` without `PROXY_LOG` no longer writes the log file. Production always supplies it through `runtime_spec::environment`; the watchdog and tests never relied on the implicit default. If a future entrypoint configures relay without `PROXY_LOG`, it must add the key.
