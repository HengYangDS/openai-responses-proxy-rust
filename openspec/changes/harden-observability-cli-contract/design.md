# Design

## Context

Three code paths write operational lines: the relay's `operational_log::log` (file plus stderr), the lifecycle watchdog's `log_line` (bounded file) and the listener entrypoint's `log_line` (stderr). `control::send_status` always answers 200. `application::run` pre-scans the arguments after a command for `--help`/`-h` and `parse_options` stores options without duplicate detection.

## Goals / Non-Goals

**Goals:**

- One timestamp/level formatter for all three writers without new dependencies.
- Bounded user-facing logs: the relay writes only its rotated file when configured.
- Fail-closed `/healthz`.
- Deterministic CLI parsing errors and documented machine contract.

**Non-Goals:**

- Replacing the hand-written parser with a crate, introducing tracing, or generating help text from one table (remaining follow-up).
- Changing the CLI JSON evidence shapes.

**Survey.** No new module or capability is created; a formatter is added to the existing `bounded_log` module and callers are updated.

## Decisions

**Timestamp.** `bounded_log::utc_timestamp_for(seconds)` converts Unix seconds with the civil-from-days algorithm; `operational_line(level, message)` returns `<UTC> level=<LEVEL> <message>`. Callers pass `INFO`; messages keep their existing `event=` fields. The relay applies `redact` first and writes only the file; the watchdog and entrypoint format their own lines before writing.

**Health.** `control::send_status` writes 503 unless the payload is a non-empty object whose `accepting` field is `true`; `deployment::read_runtime` already rejects non-200, so installation and reload health checks see the same failure.

**CLI.** `--help`/`-h` is handled only when it is the first argument after the command; later occurrences are parsed as options and rejected or consumed as an option value. `parse_options` keeps a `seen` set and errors on repeats, and missing required options say `Command "x" is missing required option --y.` Unknown command text becomes `Unknown command: x.` to match `Unknown option: --x.`. A CLI test covers help-as-value, duplicate options and the missing-option wording.

**Contract documentation.** `docs/reference/cli.md` gains sections for exit codes (0 success, 1 unhealthy `doctor`, 2 any other failure), JSON success/error envelopes and `next`, the `/healthz` response and status rule, and log line format, redaction, rotation and stderr behavior.

## Risks / Trade-offs

- Any external parser of the log lines must accept the new prefix; the documented format is updated in the same change. `/healthz` 503 is a visible change for probes; the only in-repo reader already checks for 200.
