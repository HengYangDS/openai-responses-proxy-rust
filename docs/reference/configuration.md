---
subject: openai-responses-proxy-rust:configuration
role: reference
state: canonical
relations:
  part_of: README.md
---

# Configuration Reference

The listener host is fixed at `127.0.0.1`. Every other setting comes from environment variables
prefixed `OPENAI_RESPONSES_PROXY_RUST_` and is validated when the process loads it. Integer values
must be decimal integers; numeric values must be finite numbers. A value outside its range fails
with `<VARIABLE> must be an integer in <min>..<max>` or `<VARIABLE> must be a finite number in
<min>..<max>`.

## Path roots

| Variable                                   | Default on macOS                                            | Default on Linux                                                    | Rule                                                                              |
| ------------------------------------------ | ----------------------------------------------------------- | ------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `HOME`                                     | the user's home directory                                   | the user's home directory                                           | Standard shell variable; never prefixed.                                          |
| `OPENAI_RESPONSES_PROXY_RUST_HOME`         | `~/Library/Application Support/openai-responses-proxy-rust` | `${XDG_DATA_HOME:-$HOME/.local/share}/openai-responses-proxy-rust`  | Data root. `~` is expanded; relative paths resolve against the working directory. |
| `OPENAI_RESPONSES_PROXY_RUST_STATE_HOME`   | `~/Library/Logs/openai-responses-proxy-rust`                | `${XDG_STATE_HOME:-$HOME/.local/state}/openai-responses-proxy-rust` | State and log root. Same expansion rules.                                         |
| `XDG_DATA_HOME`                            | not read                                                    | `$HOME/.local/share`                                                | Used only when absolute; relative or empty is ignored.                            |
| `XDG_STATE_HOME`                           | not read                                                    | `$HOME/.local/state`                                                | Used only when absolute; relative or empty is ignored.                            |
| `OPENAI_RESPONSES_PROXY_RUST_PROXY_LOG`    | `<state root>/proxy.log`                                    | `<state root>/proxy.log`                                            | Log path; used only when absolute.                                                |
| `OPENAI_RESPONSES_PROXY_RUST_WATCHDOG_LOG` | `<state root>/watchdog.log`                                 | `<state root>/watchdog.log`                                         | Log path; used only when absolute.                                                |

## Listener and logs

| Variable                                                | Default            | Accepted range                   | Purpose                          |
| ------------------------------------------------------- | ------------------ | -------------------------------- | -------------------------------- |
| `OPENAI_RESPONSES_PROXY_RUST_PROXY_PORT`                | `8792`             | `1`–`65535`                      | Loopback listener port.          |
| `OPENAI_RESPONSES_PROXY_RUST_PROXY_LOG_MAX_BYTES`       | `4194304` (4 MiB)  | `4096`–`67108864` (4 KiB–64 MiB) | Proxy log rotation threshold.    |
| `OPENAI_RESPONSES_PROXY_RUST_PROXY_LOG_BACKUP_COUNT`    | `3`                | `0`–`10`                         | Retained proxy log backups.      |
| `OPENAI_RESPONSES_PROXY_RUST_WATCHDOG_LOG_MAX_BYTES`    | `524288` (512 KiB) | `4096`–`67108864` (4 KiB–64 MiB) | Watchdog log rotation threshold. |
| `OPENAI_RESPONSES_PROXY_RUST_WATCHDOG_LOG_BACKUP_COUNT` | `2`                | `0`–`10`                         | Retained watchdog log backups.   |

## Request, upstream, and recovery

| Variable                                                        | Default             | Accepted range                     | Purpose                                           |
| --------------------------------------------------------------- | ------------------- | ---------------------------------- | ------------------------------------------------- |
| `OPENAI_RESPONSES_PROXY_RUST_UPSTREAM_TIMEOUT`                  | `900` seconds       | `0.001`–`3600`                     | Total upstream request timeout.                   |
| `OPENAI_RESPONSES_PROXY_RUST_UPSTREAM_READ_TIMEOUT`             | `240` seconds       | `0.001`–`3600`                     | Upstream read timeout.                            |
| `OPENAI_RESPONSES_PROXY_RUST_REQUEST_BODY_MAX_BYTES`            | `67108864` (64 MiB) | `4096`–`268435456` (4 KiB–256 MiB) | Accepted client request body size.                |
| `OPENAI_RESPONSES_PROXY_RUST_REQUEST_BODY_TIMEOUT`              | `30` seconds        | `0.001`–`300`                      | Client request body read timeout.                 |
| `OPENAI_RESPONSES_PROXY_RUST_SSE_BUFFER_MAX_BYTES`              | `67108864` (64 MiB) | `4096`–`268435456` (4 KiB–256 MiB) | Buffered server-sent event data.                  |
| `OPENAI_RESPONSES_PROXY_RUST_CATALOG_TIMEOUT`                   | `30` seconds        | `0.001`–`300`                      | Upstream `/models` catalog timeout.               |
| `OPENAI_RESPONSES_PROXY_RUST_CATALOG_MAX_BYTES`                 | `8388608` (8 MiB)   | `4096`–`67108864` (4 KiB–64 MiB)   | Accepted upstream catalog size.                   |
| `OPENAI_RESPONSES_PROXY_RUST_RESPONSE_FAILED_COMPACTION_BUDGET` | `524288` (512 KiB)  | `4096`–`67108864` (4 KiB–64 MiB)   | Compacted payload budget after `response_failed`. |
| `OPENAI_RESPONSES_PROXY_RUST_RESPONSE_FAILED_MAX_STAGES`        | `3`                 | `0`–`8`                            | Recovery attempts after `response_failed`.        |

## Watchdog

| Variable                                           | Default       | Accepted range | Purpose                               |
| -------------------------------------------------- | ------------- | -------------- | ------------------------------------- |
| `OPENAI_RESPONSES_PROXY_RUST_WATCHDOG_INTERVAL`    | `15` seconds  | `0.1`–`3600`   | Delay between listener health checks. |
| `OPENAI_RESPONSES_PROXY_RUST_WATCHDOG_MAX_BACKOFF` | `120` seconds | `0.1`–`86400`  | Maximum restart backoff.              |

## Installed runtime configuration

`install` resolves the values above from its own environment, together with `--port` for a first
installation, and writes them into `runtime-config.json` inside the payload generation next to the
installed executable. That record carries `install_dir`, `log_dir`, the listener port, log
retention, timeouts, buffer sizes, watchdog values, and recovery values; it is the installed
runtime configuration for the generation.

- The native supervisor starts the watchdog executable, and the watchdog projects the selected
  generation's record into the listener's environment, so the supervised listener does not depend
  on a later shell's environment. The macOS launch agent passes `HOME`; the Linux unit runs the
  watchdog the same way.
- `status`, `doctor`, `reload`, `rollback`, and `uninstall` read the installed port from that
  record. `--port` changes a first installation; an upgrade preserves the installed port unless
  `--port` is passed explicitly.
- An invalid value is refused when it is loaded, whether during installation or when a runtime
  starts.

The command grammar and process outcomes belong to [CLI](cli.md); installation verification and
lifecycle steps belong to [Install and verify](../guides/install.md).
