---
subject: openai-responses-proxy-rust:reference-cli
role: reference
state: canonical
relations:
  part_of: README.md
---

# CLI Reference

The executable is `openai-responses-proxy-rust`. It reports the version in `VERSION` and the seven
public commands:

| Command     | Purpose                                                                 |
| ----------- | ----------------------------------------------------------------------- |
| `install`   | Verify a signed release asset and install or upgrade the user service.  |
| `status`    | Show installed state, listener health, and retained rollback evidence.  |
| `doctor`    | Diagnose the installed product without mutation.                        |
| `recover`   | Resolve an interrupted installation or purge transaction.               |
| `reload`    | Restart the supervised runtime, or start it when stopped.               |
| `rollback`  | Converge on one explicit installed or retained release.                 |
| `uninstall` | Remove the native service and, with `--purge`, the owned payload state. |

`install` requires `--asset` and `--trust-anchor`; the archive's sibling manifest, `SHA256SUMS`,
and signature are required as well. The accepted platforms are `macos-arm64` and `linux-x86_64`.

The installed runtime configuration owns the listener port once a generation is selected, so
`status`, `doctor`, `reload`, `rollback`, and `uninstall` read the installed port. `--port` on
`install` sets the port for a first installation and is ignored for an upgrade unless it is
explicitly passed.

Product-scoped environment variables use the `OPENAI_RESPONSES_PROXY_RUST_` prefix. The default
loopback port is `8792`. `--json` emits stable JSON; the command grammar, exit codes, JSON envelopes and health
endpoint are described below.

## Exit codes

| Code | Meaning                                                                 |
| ---- | ----------------------------------------------------------------------- |
| 0    | The command succeeded, or `--help` / `--version` printed and exited.    |
| 1    | `doctor` ran and reported an unhealthy installation.                    |
| 2    | Any other failure: usage error, lifecycle error, or installation error. |

## JSON output

`--json` writes one JSON object to stdout on success and one JSON object to stderr on failure.
Success output contains the command evidence fields plus `next`, which is the next command string
or `null`. Failure output has the shape
`{"error":{"code":"...","message":"...","next":"..."}}`. Without `--json`, human-readable frames
are printed to stdout and errors to stderr. Parsing rules:

- `--help` and `-h` are recognised only as the first argument after a command; elsewhere they are
  treated as option values or unknown options.
- Options may be given once; a repeated option is a usage error.
- A missing required option reports `Command "<name>" is missing required option --<option>.`

## Health endpoint

`GET /healthz` on the loopback listener returns `200` only when the runtime status projection is
non-empty and `accepting` is `true`; otherwise it returns `503` with the same JSON body (an empty
object when the projection failed). The body contains the release, payload and receipt digests,
counters, upstream classifications, the last failure, resolver status and `active_responses`.
Deployment, reload and status checks treat a non-200 answer as unhealthy.

## Logs

Operational, watchdog and listener entry lines start with a UTC timestamp and a level:
`YYYY-MM-DDTHH:MM:SSZ level=INFO event=...`. The relay operational log is written only when the
runtime configuration supplies an absolute `PROXY_LOG` path, has its message redacted and truncated to 1 KiB before the prefix,
and rotates by size. It is not mirrored to stderr, so the launchd stderr file only receives
startup entry lines and crash output. Watchdog lines use the same prefix and rotate by their own
settings.
