# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- ETHOS moves to 0.3.0-beta.4 (`rebind-ethos-0-3-0-beta-4`); the runtime rebinds to 0.3.0-beta.4.

## [0.3.6] - 2026-12-31

### Changed

- The loopback listener installs SIGINT and SIGTERM handlers that stop accepting and drain in-flight connections within the existing drain timeout; a failure to install the signal stream or thread is logged, and non-unix builds keep the previous behaviour.

### Fixed

- Local-client admission matches HTTP header names case-insensitively for `Host`, `Origin` and `Sec-Fetch-*`, so clients that send lowercase header names such as codex CLI are admitted instead of refused with `403 local_client_required`; lowercase browser headers are now refused as well.

## [0.3.5] - 2026-12-31

### Changed

- Downstream writes, including SSE frames, the terminal chunk, error payloads and JSON responses, are bounded by the remaining exchange deadline; admission counting uses RAII guards that release once, and opened upstream responses are leased so no exit path leaves thread-local entries behind.
- Serving bounds request lines and header lines at 8 KiB, headers at 100, and the request line and header block at 5 seconds each; connections above 128 concurrent ones receive `503`, and the listener uses blocking `accept` with a loopback wake-up and a bounded drain.
- SSE events are written once per upstream chunk under one write-deadline window; raw events and payload `response` objects are borrowed instead of cloned, and the protocol SSE helpers take references.
- Request JSON whose encoded `Value` would exceed an estimated 64 MiB is rejected with `413` and code `request_expansion_rejected`; the default `REQUEST_BODY_MAX_BYTES` is now 16 MiB (range unchanged).
- Relay settings are stored as `Arc<Settings>`, so each accessor clones a pointer instead of the settings.
- Log lines carry a UTC timestamp and level; relay operational log lines are written only to the configured log file and are no longer mirrored to stderr; `/healthz` returns 503 unless accepting; the CLI accepts `--help` only as the first option, rejects duplicate options and names a missing required option.
- Release packaging pins Rust 1.100.1 with rustfmt and clippy components through mise, enables thin LTO, a single codegen unit and symbol stripping, and guards the package task on a clean tree, the `v$VERSION` tag, signing, path remapping and fixed tar ownership. The compatibility page states macOS 11 and glibc 2.34. `serde_json`'s `unbounded_depth` feature is removed and `rustls` features are listed explicitly, with no behaviour change.
- The crate roots no longer re-export dependency crates under short aliases, and `unreachable_pub` is denied workspace-wide.

### Fixed

- Listener test timeouts have more headroom and each harness request is sent in one write; listener tests retry ports and recheck child liveness after connect; drain and refusal tests are deterministic; and relay admission and settings tests are serialized, removing the intermittent Proof failures.

## [0.3.4] - 2026-12-30

### Changed

- Dialogue recovery now has one implementation in `protocol::recovery::input::build_recovery`; `recover_dialogue` delegates to it, and a literal `$dict`-encoded request body keeps its full envelope when recovered.
- The relay writes its operational log file only when the runtime configuration supplies an absolute `PROXY_LOG` path; a process that never configures relay settings no longer writes the default user log or emits the stderr line.

## [0.3.3] - 2026-12-30

### Fixed

- Protocol compaction and dialogue recovery now return the remapped `input_dependencies`, and the relay stores them after response-failed compaction, response-failed dialogue, capacity and provider-bound recovery, so a second recovery stage evaluates dependencies against the current body and a stale required index returns `INDEX_OUT_OF_RANGE` instead of panicking.

### Changed

- Removed the unreachable `XDG_BIN_HOME` command-path branch and its helpers; the installed command link remains `~/.local/bin/openai-responses-proxy-rust`.

## [0.3.2] - 2026-12-29

### Fixed

- Catalog responses that end on overflow, an incomplete upstream read or a read error after chunked headers were sent now close the downstream connection instead of leaving a truncated chunked body on a reusable connection.
- A held-event buffer-limit error in the SSE main loop now returns the shared `buffer_limit` result and 503 payload instead of escaping as a handler exception.
- The provider-bound degradation hold flag is recomputed from the current degradation state on every stream read, so a later reconnect no longer holds upstream error events after degradation is disabled.
- A degraded-retry HTTP error whose body cannot be read now returns the 504 deadline or 502 `upstream_error_body_unreadable` response instead of closing the connection with no response.
- `upstream_client::close` releases the response value from both thread-local maps, and the unreadable error-body path closes its upstream response, so long-lived connections no longer leak one response value per request.
- JSON responses with `status: incomplete` are no longer counted as `responses_completed`; they record a `response_incomplete` failure like the SSE path.

## [0.3.1] - 2026-12-28

### Fixed

- `open_upstream` now mutates the caller's `Exchange` in place, so recovery state from a retry — the provider-bound degradation flag and sanitized body, the input-variant and capacity flags, and the recovery metrics — reaches the downstream JSON and SSE relay. `/healthz` now records `provider_bound_content_recovery_accepted` after a successful degraded retry on both paths.

## [0.3.0] - 2026-12-28

### Changed

- ETHOS moves to 0.3.0-beta.3 (`rebind-ethos-0-3-0-beta-3`), the release with the change-scope gate fix, the rebuilt-tag publication fix and the rule-derived selection reasons; the runtime rebinds to 0.3.0-beta.3.
- ETHOS moves to 0.3.0-beta.1 and the Cargo lock to the latest stable releases: cc 1.16.0, proc-macro2 1.0.109, thiserror 2.0.24 and thiserror-impl 2.0.24, and `openspec/config.yaml` gains the shared derived-measures design rule.
- Replaced `Result<T, String>` with a typed `runtime::errors::ProductError` across every crate, with `Display`, `std::error::Error`, typed accessors and `errors::Result<T>`. Wire text is unchanged.
- Replaced the Python-style error messages and type names (`NoneType`, `dict`, `str`, `int`, `float`, `bool`, `PosixPath`, `Decimal`, `Fraction`, `UUID`, `object is not callable`, `<urlopen error ...>`, codec and `os.PathLike` wording) with product English and one shared `runtime::json_value::type_name`. `ConfigurationError` and `UnknownError` are now `runtime::errors` constants. This is a breaking change to message text.
- Replaced the Python-style error class names in logs, HTTP error `reason` values, CLI problem text and encoded `$error.type` fields with product-native classes defined once in `runtime::errors` (for example `ValueError` becomes `InvalidValueError`, `urllib.error.HTTPError` becomes `UpstreamHttpError`, and `openai_responses_proxy_rust.errors.InstallError` becomes `InstallError`). `protocol` now depends on `runtime`. This is a breaking change to the labels only; messages and classifications are unchanged.
- Added a typed owner for the relay's exchange state and moved the exchange construction and recovery flags into it.
- Passed the serving connection's downstream transport directly through the relay and removed the global transport registry and its dead fallback branches; removed the unreachable pass-through facades and dead relay code left by earlier rewrites.
- Gave the wire error payloads one protocol owner with distinct recovery and stream exhaustion builders, and replaced the relay's two module aliases with one import.
- Extracted the retry and recovery decision into a pure function of the exchange state and attempt outcome, executed by the existing side-effecting callers, with tests for the HTTP and transport ladders.
- Declared the workspace lint policy in `rust/Cargo.toml`, enabled `rust_2018_idioms`, `unused_qualifications` and `missing_debug_implementations`, and relied on the workspace `unsafe_code = "forbid"` lint.
- Removed the remaining Python-oriented documentation references, corrected the `reload` and `rollback` wording in the CLI help and lifecycle guide, and removed stale migration residue.

### Fixed

- The relay now retries an upstream `invalid_encrypted_content` rejection once with the sanitized request body; the provider-bound degradation path existed but its prepared body could never be applied, so that recovery was dead.

## [0.2.0] - 2026-12-25

### Added

- Native installation and lifecycle: signed release admission, immutable payload generations, a transactional journal with rollback and recovery, launchd and systemd user supervision with the product watchdog, serving-identity proof, `reload`, `rollback`, and `uninstall --purge`.

### Changed

- Removed the rust-anything migration scaffolding (`rust/DECISIONS.md`, `GLOSSARY.md`, `HANDOFF.md`, `MAP.md`, `app-cases/`, obligation files, `research/`, workspace metadata, and identifier source) and the port-provenance comments from Rust sources. The native-install and Linux-acceptance decisions now live in `docs/decisions/` as DR-0002 and DR-0003.
- Merged the duplicated `posix_join` and `protocol` value helpers into their existing owners (`runtime::config` and `replay::pyval`), and corrected the product name in the OpenSpec specs.
- Repaired repository paradigm documentation: DR-0001 now uses the canonical decision-record front matter and the decisions index table, and added the projected GitHub Actions verification workflow.
- Recorded the Linux x86_64 systemd acceptance on an isolated Debian bookworm amd64 host: install 0.1.0, unchanged repeat, invalid asset refusal, upgrade 0.1.1, rollback 0.1.0, reload, `KillMode=control-group` stop/start, and `uninstall --purge` ending at `not_installed` (DR-0003).
- Upgrades and rollbacks now rebind the native service with bounded stop/start supervision; the installed runtime configuration owns the listener port. This is a product decision recorded in DR-0002.
- Moved the locked ETHOS tool from `0.2.0-beta.18` to `0.2.0` and converged the repository hook runtime to the installed 0.2.0 release.
- Recorded the archived OpenSpec Changes `product-release-identity`, `rust-rewrite`, `rust-scaffold`, `screen-surface`, and `rebind-ethos-0-2-0`.
- Removed the unreachable protocol-v2 serving handoff: the `/control/handoff` route, the handoff child role, the handoff session and transaction modules, and the unused `pending_handoff_wait` CLI helper. `/healthz` now reports the runtime identity without handoff fields. The decision is recorded in DR-0004.
- Removed eight unreferenced public items left by earlier rewrites: `PublicOutcome`, `install_error_with_class`, `ServiceError::is_unavailable`, `PayloadTransaction::rollback_if_prepared`, `transport::with_transport`, `runtime::config::path_buf_join`, `RELEASE_PRINCIPAL`, and `release_title`.

### Fixed

- The upstream default `User-Agent` is now `openai-responses-proxy-rust/<version>`, and native child environments no longer filter `PYTHON*`, `PYINSTALLER_*`, or `_PYI_*` variables or set `PYINSTALLER_RESET_ENVIRONMENT`.
- The relay now reads its timeouts, buffer limits, log retention, and log path from the validated runtime configuration instead of hard-coded defaults, so configured values take effect.
- Payload purge can resume after an interrupted deletion instead of refusing a declared file that is already gone.
- Native process inspection reads the full command line after the pid and uid fields rather than treating the user id as part of the command.

## [0.1.0] - 2026-12-23

### Added

- First standalone pure Rust release of `openai-responses-proxy-rust`. One native binary carries the lifecycle CLI and the loopback proxy server, keeps the Responses wire contract and Codex collaboration and tool-call behavior, and needs no external runtime or fallback.
- Platform release packages for `macos-arm64` and `linux-x86_64` with manifests, `SHA256SUMS`, a signed checksum inventory, and an allowed-signers trust anchor.
- The `docs/` documentation home covering architecture, decisions, governance, installation, and reference material.

### Changed

- Documented the request projection, replay validation refusals, and upstream failure recovery in `docs/reference/compatibility.md`.
- Documented the environment variables, defaults, accepted ranges, path roots, and the installed runtime configuration (`docs/reference/configuration.md`).
- Documented how a client reaches an upstream through the loopback listener: the base-URL route shape, the loopback-only rule for `http` upstreams, port selection, the health endpoint, and the request projection (`docs/guides/client-route.md`).
- Renamed the product, executable, display name, environment prefix, service identifier, and release namespace from the inherited `openai-responses-proxy` identity to `openai-responses-proxy-rust`. Settings now use the `OPENAI_RESPONSES_PROXY_RUST_` prefix, and this is a breaking change from the first standalone release.
- Reset the standalone product version from the inherited release line `8.0.11` to `0.1.0`; the initial `v8.0.11` release is withdrawn and replaced by `v0.1.0`.
- Declared the `main` and `dev` branches and `v*` tags as protected refs, and require the documentation registry and Rust layout checks in Proof.

### Fixed

- Recorded CLI cases and current documentation now describe the standalone product identity and version rather than the inherited ones.
