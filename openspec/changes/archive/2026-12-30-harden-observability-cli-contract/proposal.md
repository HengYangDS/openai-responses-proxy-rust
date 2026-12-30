# Proposal

## Why

Committee P0 findings: operational log lines carry no UTC timestamp or level; the relay mirrors every log line to stderr, which under launchd lands in an unbounded `watchdog.stderr.log` that bypasses rotation; `/healthz` returns 200 even when not accepting or when the status projection fails; the CLI parser scans `--help` anywhere (so an option value `-h` prints help), says "requires an argument" for a missing required option, silently accepts duplicate options, and uses two error-text styles; exit codes, JSON envelopes and `/healthz` fields are undocumented.

## What Changes

- Add `bounded_log::utc_timestamp` and `operational_line(level, message)` and use them in the relay operational log, the watchdog log and the listener entry log; the relay log no longer mirrors lines to stderr.
- `/healthz` returns 503 when the projection is empty or `accepting` is false (the deployment health reader already treats non-200 as failure).
- CLI: recognise `--help`/`-h` only as the first option after the command; report `is missing required option --x.`; reject duplicate options; normalise unknown-command text.
- Document exit codes, the JSON success/error envelopes, the `next` field, the `/healthz` body and its counter names, the log line format, redaction and rotation in `docs/reference/cli.md`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an observability and CLI-contract hardening.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime/src/bounded_log.rs`, `rust/crates/relay/src/relay/operational_log.rs`, `rust/crates/lifecycle/src/lifecycle/watchdog.rs`, `rust/crates/serving/src/serving/{entrypoint,control}.rs`, `rust/crates/cli/src/cli/application.rs`, `rust/crates/cli/tests/cli.rs`, `docs/reference/cli.md`.
- Log lines gain a `YYYY-MM-DDTHH:MM:SSZ level=INFO ` prefix; `/healthz` status changes from always 200 to 200 only when accepting; three CLI error messages change.
