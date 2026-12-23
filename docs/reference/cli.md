---
subject: openai-responses-proxy-rust:reference-cli
role: reference
state: canonical
relations:
  part_of: README.md
---

# CLI Reference

The executable is `openai-responses-proxy-rust`. It reports the version in `VERSION` and the seven public commands:

| Command     | Purpose                                                        |
| ----------- | -------------------------------------------------------------- |
| `install`   | Install or upgrade the native user service (bounded in 0.1.0). |
| `status`    | Show installed state and listener health.                      |
| `doctor`    | Diagnose the installed product without mutation.               |
| `recover`   | Resolve an interrupted installation or purge transaction.      |
| `reload`    | Hand off the installed service, or start it when stopped.      |
| `rollback`  | Converge on one explicit installed or retained release.        |
| `uninstall` | Remove the native service and optionally its owned state.      |

Product-scoped environment variables use the `OPENAI_RESPONSES_PROXY_RUST_` prefix. The default loopback port is `8792`. `--json` emits stable JSON; the command grammar and exit codes follow the recorded CLI cases.
