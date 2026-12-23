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
| `rollback`  | Return to the verified retained predecessor release.                    |
| `uninstall` | Remove the native service and, with `--purge`, the owned payload state. |

`install` requires `--asset` and `--trust-anchor`; the archive's sibling manifest, `SHA256SUMS`,
and signature are required as well. The accepted platforms are `macos-arm64` and `linux-x86_64`.

The installed runtime configuration owns the listener port once a generation is selected, so
`status`, `doctor`, `reload`, `rollback`, and `uninstall` read the installed port. `--port` on
`install` sets the port for a first installation and is ignored for an upgrade unless it is
explicitly passed.

Product-scoped environment variables use the `OPENAI_RESPONSES_PROXY_RUST_` prefix. The default
loopback port is `8792`. `--json` emits stable JSON; the command grammar and exit codes follow the
recorded CLI cases.
