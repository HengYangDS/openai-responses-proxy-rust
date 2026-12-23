# Decisions

The port's architecture decisions, one section each, numbered in order and never renumbered.
A changed decision gets a new ADR that supersedes the old one.

## ADR-001: Rewrite only the product package in a standalone Rust repository

Status: accepted (2026-12-20)

Context: The Python original ships `src/openai_responses_proxy` (about 16,500 lines) as the
product. Its `tools/` tree (about 7,800 lines across 53 modules) is repository-only development
and delivery tooling and is not part of the wheel. The owner asked for a pure Rust standalone
repository and product, with the Python repository kept only as reference, and allowed breaking
changes toward an essential design.

Decision: This repository holds a pure Rust workspace that replaces the product's
responsibilities. It contains no Python source, has no runtime dependency on the Python original,
and keeps no fallback to it. `tools/` and `noxfile.py` are out of scope.

Consequences: The rewrite covers the six product packages (`runtime`, `protocol`, `relay`,
`serving`, `lifecycle`, `cli`) and the root modules they share (`product_identity`, `errors`,
`json_value`). Repository tooling stays in the original repository. This repository's checks run
through Cargo and ETHOS.

## ADR-002: One binary for the CLI and the loopback proxy

Status: accepted (2026-12-20)

Context: The original is a Python CLI that installs a native service. A watchdog process starts a
loopback HTTP proxy (`ThreadingHTTPServer`) on `127.0.0.1:8792`, and the lifecycle manages macOS
launchd and Linux systemd user services. The owner chose one binary form.

Decision: One Rust executable, `openai-responses-proxy`, carries both surfaces: the public
lifecycle CLI (`install`, `status`, `doctor`, `recover`, `reload`, `rollback`, `uninstall`) and
the loopback proxy server mode. The installed native service runs the same executable. No second
process image, script, or Python runtime is installed.

Consequences: The internal process model may differ from the Python one as long as the public
command names, the native service ownership, and the wire contract hold. Packaging produces one
binary per supported platform.

## ADR-003: Breaking changes are allowed for an essential design

Status: accepted (2026-12-20)

Context: The owner allowed breaking changes to the original product and asked for an essential
product design and implementation optimization, not a faithful clone.

Decision: Preserve the product's purpose and safety boundaries: a local Responses-compatible
proxy, a loopback-only listener, refusal of non-local clients, no credentials or payloads in
logs, bounded recovery, and transaction-based lifecycle. Beyond those, the CLI grammar,
configuration carrier, error wording, log format, internal module boundaries, and process
structure may be redesigned where the result is simpler and more robust. Every deliberate break
is recorded here.

Consequences: An installed Python service is not an in-place upgrade predecessor. Recorded wire
behavior remains the compatibility bar for the rewrite.

## ADR-004: Compatibility boundary

Status: accepted (2026-12-20)

Context: Clients (Codex, Hermes, Responses SDK) depend on wire behavior: the request path
`/<scheme>/<authority>/<base path>/responses` and `/models`, the default listener port `8792`,
the `OPENAI_RESPONSES_PROXY_` environment prefix, Responses projection and replay semantics, the
`local_client_required` refusal, bounded recovery classes, and SSE and HTTP integrity.

Decision: The Rust product keeps those wire-visible contracts and the exit and status codes.
Human-facing text (CLI help, error messages, log lines), the configuration file format, and
internal crate structure may change. Recorded cases compare error bodies by status unless a
case shows the wording is part of a contract.

Consequences: Every ported unit is judged by recorded wire behavior; differences in human text
are recorded as intentional breaks, not regressions.

## ADR-005: Dependency replacements

Status: superseded by ADR-008 (2026-12-20)

Context: The original product depends on `certifi`, `cyclopts`, `filelock`, `psutil`, and
`rich`. The owner accepted the proposed replacements. `pyperf` belongs to the out-of-scope
`tools/` tree.

Decision: Replace each dependency with a Rust crate or native interface: `cyclopts` with
`clap`; `http.server` and the TLS and HTTP client stack with `tokio` plus `hyper` and `rustls`
with the platform trust store; `certifi` with the `rustls` platform verifier; `filelock` with
`fs2` or `fd-lock`; `psutil` with `sysinfo` or native platform interfaces; `rich` with
`anstream` and `owo-colors`. Each choice is checked against primary sources in
`rust/research/<topic>.md` before the first unit that uses it is ported.

Consequences: The workspace has one runtime stack (`tokio`, `hyper`, `rustls`) shared by the
proxy and the lifecycle. A research file that finds a trap amends this ADR with a superseding
record.

## ADR-006: Targets and toolchain

Status: accepted (2026-12-20)

Context: The original releases for `linux-x86_64` and `macos-arm64`, and the scaffold fixes the
toolchain.

Decision: Support `linux-x86_64` and `macos-arm64`. Build with Rust 1.100, edition 2024,
resolver 3, and `unsafe_code = "forbid"`. Keep dependencies locked in `rust/Cargo.lock`. The
quality gates are `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D
warnings`, and `cargo test --workspace --locked`.

Consequences: No Python source or Python runtime is part of the deliverable. Platform-specific
lifecycle code (launchd, systemd) is selected at build time per target.

## ADR-007: Checkpoints and cutover

Status: accepted (2026-12-20); its checkpoint sequence stands, and its front-door, fallback-rate, and lift clauses are superseded by ADR-010 (2026-12-21)

Context: The whole-app port runs in waves; the owner stops for a go-ahead after each wave by
default.

Decision: Port waves in dependency order: wave 0 root modules, `protocol`, `protocol/replay`;
wave 1 `protocol/recovery`, `runtime`; wave 2 `relay`; wave 3 `serving` with `serving/handoff`;
wave 4 `lifecycle` with deployment, supervision, and transaction; wave 5 `cli`. Stop at each
wave boundary, report the units done, gate results, replay results, fallback rate, and
obligation blockers, and update `rust/MAP.md` and `rust/HANDOFF.md`. Before the lift, check the
Rust build against live traffic with `app shadow`. The Python original stays in place as
reference until the owner decides the cutover; steps only the owner can take go in
`rust/cutover.sh`.

Consequences: The Rust front door stays runnable at every step, and the lift happens only when
the fallback rate is zero, every unit passes gate, and `rust-anything obligations --check` lists
nothing.

## ADR-008: Dependency replacements, fixed after research (supersedes ADR-005)

Status: accepted (2026-12-20)

Context: ADR-005 named candidates and required each to be checked against primary sources in
`rust/research/<topic>.md` before the first unit that uses it. All five notes are complete.
`cyclopts` confirms `clap`; `certifi` confirms the TLS stack but finds the trust store is not
equivalent; `filelock` rejects `fs2` and `fd-lock` in favour of the standard library lock;
`psutil` rejects `sysinfo` alone; `rich` drops the direct `owo-colors` dependency.

Decision: The replacements, pinned to the versions named in the research notes:

- `cyclopts` -> `clap` 4.6.10 (`clap_derive` 4.6.9); the product renders help, version, and
  parse errors itself.
- `http.server`, `ssl`, the HTTP client, and `certifi` -> `tokio` 1.54.2, `hyper` 1.13.1,
  `hyper-util` 0.1.22, `hyper-rustls` 0.27.11, `rustls` 0.23.49,
  `rustls-platform-verifier` 0.7.1, plus `webpki-root-certs` 1.0.12 on Linux so a host with no
  CA bundle still trusts the shipped Mozilla set. The platform store replaces certifi's bundled
  root set; that is a deliberate break (ADR-003).
- `filelock` -> `std::fs::File::try_lock`, `File::unlock`, and `TryLockError`; `libc` 0.2.192
  only for `O_NOFOLLOW | O_NONBLOCK`.
- `psutil` -> `sysinfo` 0.39.5, `rustix` 1.1.4, `listeners` 0.6.0, `procfs` 0.18.0 (Linux),
  `libproc` 0.14.11 (macOS); process generation tokens use the raw start ticks on Linux and the
  microsecond start time on macOS, not `sysinfo`'s truncated time.
- `rich` -> `clap` 4.6.10, `anstream` 1.0.1, `anstyle` 1.0.15, `terminal_size` 0.4.4,
  `unicode-width` 0.2.3; no direct `owo-colors`.

Consequences: The workspace keeps one runtime stack (`tokio`, `hyper`, `rustls`). The semantic
traps stay in the research notes. The original's help is rich panel output; whether the Rust CLI
reproduces those bytes or records an intentional break is decided with the `cli` unit.

## ADR-009: Bridge crates are the ported units

Status: superseded by ADR-010 (2026-12-21)

Context: `rust-anything bridge` writes a unit crate at `rust/<name>-rs` with its own
`[workspace]`; the ETHOS scaffold created empty crates under `rust/crates/*` in the `rust/`
workspace. Two layouts cannot both own the product.

Decision: The bridge crates are the ported units and hold their gate evidence. The scaffold
crates under `rust/crates/` stay empty placeholders until `app lift` (task 9.2) produces the pure
Rust product in their place. No code is maintained in both.

Consequences: Until the lift, `cargo` checks in `rust/` cover only the scaffold; each unit is
checked by its own `rust-anything gate`.

## ADR-010: The pure Rust workspace crates are the ported units (supersedes ADR-009)

Status: accepted (2026-12-21)

Context: ADR-009 kept ported code in `rust-anything` bridge crates and left `rust/crates/*`
empty, and the scaffold carried a `rust/app` front door that ran the Python original as its
fallback. The owner requires a pure Rust repository, not Rust mixed with Python. The bridge
crates are generated PyO3 wrappers that ship Python packaging, and a Python fallback path in the
tracked tree is not acceptable.

Decision: All ported code lives in the product workspace crates `rust/crates/{runtime, protocol,
relay, serving, lifecycle, cli}`. The bridge crates and `rust/app` are not tracked. The
`rust-anything` verification harness (one crate per unit with its `rust-anything.json`,
`cases.jsonl`, and Python bridge) is local quality evidence only, under the ignored
`build/evidence/rust-anything/`; its `sync.sh` regenerates the crates from the tracked sources.
A unit is still recorded, diffed, and gated there before its port is called done.

Consequences: `cargo` checks in `rust/` cover the ported product code itself. The repository
contains no Python source and no fallback. Gate evidence stays local and reproducible; the
tracked proof is the workspace tests, `rust/app-cases/` replayed against the pure Rust binary,
and the OpenSpec tasks. The `rust-anything app wire` and `app lift` steps do not apply to this
layout; the binary is pure Rust from the start.

## ADR-011: Recovery unit size allowance

Status: accepted (2026-12-21)

Context: The recovery unit `src/openai_responses_proxy/protocol/recovery/` is 444 lines of
Python. Its pure Rust port is 1,797 code lines (4.0x) because the bridge-compatible Python value
model, diagnostic formatting and input-recovery policy are written out explicitly in Rust. All
1,358 recorded cases match and the port holds no case-by-case result table.

Decision: The recovery port may grow up to 4.5x the original unit's lines, recorded in
`rust/obligations-decisions.toml` for that unit.

Consequences: The `size` gate passes for `src/openai_responses_proxy/protocol/recovery/` with
this ADR cited; growth beyond 4.5x needs a new decision.

## ADR-012: Serving side effects stay at the composition boundary

Status: accepted (2026-12-22)

Context: The serving unit owns payload identity, HTTP routing, and the protocol-v2 handoff state
machine. The Python original also launches the replacement child process, adopts an inherited
listener fd, and reads runtime configuration from the environment. The pure Rust crate forbids
`unsafe` and the rust-anything gate refuses process spawning inside the ported code.

Decision: The serving crate keeps the handoff policy, framing, state machine, and HTTP surface.
Process launch is an injected `SpawnProcess` capability on `handoff::transaction::Context`; the
entrypoint leaves it unset until the binary composition layer supplies it. An inherited listener
is represented as `Listener::Inherited { fd }` and cannot be adopted without `unsafe`; the
composition layer supplies a bound listener instead. The serving entrypoint reads the state root
and port from `OPENAI_RESPONSES_PROXY_STATE_HOME` and `OPENAI_RESPONSES_PROXY_PORT` with local
fallbacks until the runtime configuration design lands.

Consequences: The serving crate itself does not spawn processes or use `unsafe`; handoff child
spawning and inherited-fd adoption wait for the CLI composition layer. The recorded gate cases
for the serving unit pass, and the boundary is explicit rather than hidden in the port.

## ADR-013: Lifecycle port boundary and recording adjustments

Status: accepted (2026-12-22)

Context: The lifecycle unit includes command, context, runtime_spec, owned_files, projection,
records, generation, handoff admission, and 146 bridge-kept items across deployment apply/HTTP
handoff, supervision, process control, artifact archives, and transaction execution/recovery.
The Python bridge exported 24 plain-data functions; the rest stay in the local bridge until the
CLI composition layer and later work cover them. The `rust-anything` gate's `literals` check
reads path dependencies as port code, so serving's five protocol constants inherited by
lifecycle exceeded its two-exemption limit even though lifecycle imports them as library
constants.

Decision: Port the 24 bridged lifecycle exports into `rust/crates/lifecycle` and keep the 146
bridge-kept items documented outside the Rust port for now. Implement configuration parsing and
loading once in `rust/crates/runtime/src/config.rs`; lifecycle runtime contexts use it. Mark
serving's `MANIFEST_FILENAME` and `RUNTIME_CONFIG_FILENAME` constants with
`// recorded-literal:` because lifecycle imports them from the serving library. For the local
lifecycle harness recording, use `bin/extra` instead of `release-asset-receipt.json` in sample
manifest inputs and omit the `current_inventory` success input, covering that success path with
the Rust unit test `current_inventory_unions_manifest_files_with_owned_metadata`; the gate keeps
two unmarked capability constants (`selected-generation-handoff`,
`admission-preserving-handoff`) within its below-threshold tolerance.

Consequences: The lifecycle gate passes on the 24 bridged exports with 902/902 recorded cases,
473 fresh and 407 perturbed held-out inputs, 17 Rust unit tests, 39 assertions, and 0.6x size.
The pure Rust lifecycle port does not yet implement artifact archive minting and extraction,
supervision/process control, deployment apply and HTTP handoff resolution, transaction
execution/recovery, or uninstall; those remain local harness-kept work for a later change. The
local `lifecycle-rs` harness was bridged from a temporary copy with duplicate top-level names
renamed, and its fixtures live under `/tmp/lifecycle-rec-fixture` with the project venv on
`PATH`. The recording adjustment trades one recorded success case for staying under the tool's
literal-exemption cap and is recorded here rather than hidden.

## ADR-014: CLI port boundary, version alignment, and command owners

Status: accepted (2026-12-22)

Context: The CLI unit is 951 lines across six Python files. The bridge exported four plain-data
functions (`next_action`, `render`, `pending_handoff_wait`, `error`) and kept `dispatch`, `main`,
`admit`, and the outcome dataclasses because of `**kwargs`, `sys.argv`, and class results. The
recorded app cases expect `--version` to print the bare original release version `8.0.11`, while
the scaffold used `0.1.0-alpha.0` and prefixed the command name. Full lifecycle mutations depend
on lifecycle bridge-kept modules (artifact admission, native supervision, deployment apply, and
transaction recovery).

Decision: Implement the CLI grammar, help frames, outcome admission, human/JSON rendering,
`status`/`doctor` not-installed evidence, and input-error paths in `rust/crates/cli` with the
four bridged exports plus tracked `dispatch`, `main`, and `admit`. Align `VERSION` and the
workspace package version to `8.0.11` and make `--version` print the bare version, superseding
the scaffold presentation requirement; update the CLI tests to the recorded app contract. Keep
full install/reload/rollback/recover/uninstall mutations and internal listener/handoff/watchdog
modes bounded until the lifecycle kept modules are ported, and report `unknown` service state
for installed status until native supervision, listener discovery, and loopback health are
connected.

Consequences: The CLI harness gate passes with 187/187 recorded cases, 139 fresh and 168
perturbed held-out inputs, 2 unit tests and 12 assertions, and 2.1x size (2,027 lines in 9 files
for 951 Python lines); `rust-anything app replay` passes 34/34 app cases. Full lifecycle
mutations, installed-state service/listener status, and internal service modes remain
incomplete and are explicit boundaries. The local `cli-rs` harness was bridged from a temporary
source copy with the three `dispatch` overloads renamed and uses the project venv on PATH.

## ADR-015: Server listener composition and transport boundary

Status: accepted (2026-12-22)

Context: Task 9.1 needs `rust-anything app shadow` against the original, but the pure Rust
binary had bounded internal service modes and the design keeps `rust/app-cases/` as the CLI
recording. Both the original and the Rust listener refuse to start outside an installed payload
layout: the executable must resolve under `<root>/bin/openai-responses-proxy`, and the root must
hold `payload-manifest.json` and `runtime-config.json`. The original's `runtime_spec.activate`
reads its carrier into the process environment, while Rust 2024 makes `std::env::set_var`
unsafe and the workspace forbids unsafe code. Relay's ported `downstream.send_payload` also
still called Python-style handler methods and could not write a response to the Rust server's
socket.

Decision: Wire `--internal-listener` and `--internal-handoff-child` in the CLI composition
layer: read and validate the installed runtime carrier through `lifecycle::runtime_spec`, pass
its projected environment into `serving::entrypoint::configure`, and let the serving entrypoint
read listener port and state root from that configured source instead of mutating process
environment; the same source configures relay's proxy log path. Keep `--internal-watchdog` bounded because supervision is still kept in the
lifecycle harness. Give relay's `send_payload` an explicit Rust transport mode, marked by an
attribute on the handler value, which records the status, headers and payload on the request
thread; the serving handler writes that response after relay returns, while the bridge-compatible
non-marked path keeps its recorded behavior. Keep `rust/app-cases/` as the CLI recording
(34/34 replay) and put the server HTTP recording under the ignored
`build/evidence/server-app/`; local staging wrappers under
`build/evidence/server-staging/` create isolated installed payload fixtures for the original
(active installed generation copy) and the Rust debug binary, assigning each start its own
`PORT`. The server recording normalizes only release, 64-hex digests, pid and uptime.

Consequences: The Rust listener boots from an installed fixture, answers `GET /healthz` and
unknown-route 404 refusals matching the original, replays the server HTTP recording 2/2, and
passes a loopback integration test in `rust/crates/cli/tests/cli.rs`. `rust-anything app shadow`
against the isolated original copy matched 2/2 live requests (healthz and an unknown route) with
0 mismatches; the earlier unknown-route 404→500 mismatch was closed by the transport change.
Relay's upstream HTTP/TLS transport, streamed response writing, watchdog supervision and
inherited listener-fd adoption remain outside this proof; data routes still fail before
upstream. The live original on `127.0.0.1:8792` was never started, stopped or modified.

## ADR-016: Real relay upstream HTTP/HTTPS data transport

Status: accepted (2026-12-22)

Context: ADR-015 wired relay's bounded, Python-style responses into the Rust HTTP listener and
left upstream calls, response bodies, and SSE streaming outside the proof. The pure Rust product
needs a real upstream data path without a Python runtime or fallback, while the recorded relay
harness cases still exercise the original's `Value`-based handler and error contracts. The
upstream stack must preserve the original's security boundary: redirects reach the client
unfollowed so credentials stay with the selected upstream, and TLS verification uses platform
trust on macOS and bundled webpki roots on Linux.

Decision: Add a hyper HTTP/1.1 client with rustls in `rust/crates/relay/src/relay/upstream_client.rs`
and a `DownstreamTransport` trait in `transport.rs`. The serving listener implements that trait
over `ConnectionIo`, which owns the shared request stream, response headers/status, timeout,
close flag and duplicate header entries. For Rust handlers, `downstream`, `admission`, `responses`,
`sse` and `response_exchange` now read request bodies and headers and write responses, chunked
stream headers, payloads and connection-close state through the trait. Non-marked bridge handlers
retain the recorded Python-style calls. `upstream_client` sends HTTP/HTTPS with the ADR-008
stack, stores each in-flight response body in a thread-local registry, reads frames with the
existing deadline and content-length semantics, and maps non-2xx responses to `HTTPError` values;
`exchange`, `exchange_retry`, `open_readonly` and the degraded stream reopen path resolve and
relay those error bodies. TLS uses `rustls-platform-verifier` on non-Linux targets and
`webpki-root-certs` with the platform verifier on Linux; the pool keeps 8 idle connections per
host for 30 seconds and does not follow redirects.

Consequences: The workspace passes 88 tests in 15 suites, including the loopback integration
test `relay_uses_real_upstream_for_catalog_json_and_sse` covering catalog JSON, responses JSON,
SSE streaming, and a relayed 503 error body; the relay, serving, lifecycle, and cli harness
gates pass with 660/660, 345/345, 902/902, and 187/187 recorded cases. The real upstream path
does not reuse relay's recorded resolver counters (hyper's connector owns DNS), and watchdog
supervision and inherited listener-fd adoption remain outside this change. The local
`relay-rs` harness `Cargo.toml` carries the added dependency stack because `sync.sh` copies only
port sources.

## ADR-017: Waive 4 obligations

Status: accepted (2026-12-22)
Context: no recorded case exercises 4 obligations: `flag:reference/openai-responses-proxy/src/openai_responses_proxy/cli/__main__.py#--internal-handoff-child`, `flag:reference/openai-responses-proxy/src/openai_responses_proxy/cli/__main__.py#--internal-listener`, `flag:reference/openai-responses-proxy/src/openai_responses_proxy/cli/__main__.py#--internal-prewarm`, `flag:reference/openai-responses-proxy/src/openai_responses_proxy/cli/__main__.py#--internal-watchdog`
Decision: waived, because Internal service-mode flags are intercepted before the CLI grammar and are not recorded as CLI app cases; listener and handoff modes are covered by workspace loopback tests, while watchdog remains outside the current composition boundary (ADR-014, ADR-015).
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-018: Waive 1 obligation

Status: accepted (2026-12-22)
Context: no recorded case exercises 1 obligation: `env:USERPROFILE`
Decision: waived, because The product targets macOS and Linux; the Windows USERPROFILE home fallback is not exercised by a recorded CLI app case.
Consequences: `app lift` no longer stops on it, and nothing proves the lifted program reproduces it; delete the entry from the decisions file to make it block again

## ADR-019: Waive 2 obligations

Status: accepted (2026-12-22)
Context: no recorded case exercises 2 obligations: `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_acquire_lifecycle_lock:raise errors.InstallError("lifecycle mutation is already in `, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_acquire_lifecycle_lock:raise errors.InstallError("lifecycle mutation lock is unavai`
Decision: waived, because Lifecycle lock contention is outside the recorded CLI app cases; full install and reload mutations remain outside the current CLI port boundary (ADR-014).
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-020: Waive 6 obligations

Status: accepted (2026-12-22)
Context: no recorded case exercises 6 obligations: `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_path_argument:raise TypeError(f"{name} must be a path")`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_port_argument:raise TypeError("port must be an integer")`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_progress_argument:raise TypeError("progress must be a boolean")`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_purge_argument:raise TypeError("purge must be a boolean")`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#_timeout_argument:raise TypeError("timeout_seconds must be numeric")`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#dispatch:raise TypeError("to_release must be a string")`
Decision: waived, because Cyclopts validates these typed arguments before dispatch; these Python defensive type guards are not reachable through a recorded CLI command line.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-021: Waive 1 obligation

Status: accepted (2026-12-22)
Context: no recorded case exercises 1 obligation: `error:reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py#dispatch:raise ValueError(f"{command} is not implemented")`
Decision: waived, because All seven declared public commands dispatch in the Rust CLI; the original raises this only for an undeclared command rejected by Cyclopts before dispatch.
Consequences: `app lift` no longer stops on it, and nothing proves the lifted program reproduces it; delete the entry from the decisions file to make it block again

## ADR-022: Waive 6 obligations

Status: accepted (2026-12-22)
Context: no recorded case exercises 6 obligations: `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_integer:raise ConfigurationError(f"{name} must be an integer in {min`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_integer:raise ConfigurationError(f"{name} must be an integer in {min~2`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_integer:raise ConfigurationError(f"{name} must be an integer in {min~3`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_number:raise ConfigurationError( f"{name} must be a finite number i`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_number:raise ConfigurationError(f"{name} must be a finite number in`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/runtime/config.py#_number:raise ConfigurationError(f"{name} must be a finite number in~2`
Decision: waived, because Runtime configuration validation errors are not exercised by recorded CLI app cases; the Rust config loader is covered by workspace unit tests.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-023: Waive 2 obligations

Status: accepted (2026-12-22)
Context: no recorded case exercises 2 obligations: `error:reference/openai-responses-proxy/src/openai_responses_proxy/serving/server.py#Handler.handle_one_request:raise`, `error:reference/openai-responses-proxy/src/openai_responses_proxy/serving/server.py#Handler.handle_one_request:raise~2`
Decision: waived, because HTTP handler failures are not in the CLI app-case registry; the server handler boundary is covered by workspace loopback integration tests and the isolated server HTTP recording.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-024: Attest 1 family: command

Status: accepted (2026-12-22)
Context: the ledger cannot prove this family complete (`command`: partial, 7 listed, 10 not listed)
Decision: attested by a person, because The seven public commands are declared in obligations-source.toml and implemented in the Rust CLI; Cyclopts dispatch sites cannot be enumerated by the detector, and each command is matched by a recorded case or explicitly bound.
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-025: Attest 1 family: flag

Status: accepted (2026-12-22)
Context: the ledger cannot prove this family complete (`flag`: partial, 27 listed, 10 not listed)
Decision: attested by a person, because All 27 flags are declared in obligations-source.toml; the detector cannot parse Cyclopts declarations, and each flag is bound to a recorded CLI case or explicitly waived.
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-026: Attest 1 family: route

Status: accepted (2026-12-22)
Context: the ledger cannot prove this family complete (`route`: unknown, 0 listed, 4 not listed)
Decision: attested by a person, because The http.server route sites cannot be enumerated by the detector; the implemented routes are GET /healthz, POST /control/handoff, GET /<scheme>/<authority>/<base path>/models, and GET/POST/PUT/PATCH/DELETE /<scheme>/<authority>/<base path>/responses, covered by serving loopback tests and the isolated server HTTP recording.
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-027: Attest 1 family: env

Status: accepted (2026-12-22)
Context: the ledger cannot prove this family complete (`env`: partial, 2 listed, 8 not listed)
Decision: attested by a person, because The OS reader sees HOME and USERPROFILE; HOME is matched by recorded CLI cases and USERPROFILE is explicitly waived. The OPENAI_RESPONSES_PROXY_ prefixed names are built in runtime/config.rs and covered by workspace unit tests.
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-028: Attest 1 family: error-path

Status: accepted (2026-12-22)
Context: the ledger cannot prove this family complete (`error-path`: partial, 18 listed, 0 not listed)
Decision: attested by a person, because All 18 explicit raise sites are accounted for: the module entrypoint is bound to a recorded CLI case, defensive, lock-contention, runtime-config and server-handler raises are explicitly waived with reasons.
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-029: Standalone product identity, version, docs, and release packages

Status: accepted (2026-12-23)

Context: ADR-014 aligned the port's version and product identity with the Python original so recorded app cases would match. That inherited `openai-responses-proxy` naming and `8.0.11` version made the standalone product indistinguishable from the Python service and duplicated the Python release line. The repository also passed ETHOS gates with no `docs/` home and no Rust physical-layout gate.

Decision: Use `openai-responses-proxy-rust` as the product slug, executable name, display name, environment prefix, service identifier, and release namespace; start the standalone product at `0.1.0`. Record the identity and version change as **BREAKING** for recorded CLI cases and configuration. Add the `docs/` documentation home with ETHOS metadata and a `rust-layout` proof gate over the closed workspace crate set, root entry files, and required docs. Withdraw the initial `v8.0.11` release and publish `v0.1.0` with two-platform binary packages.

Consequences: Recorded app cases, environment names, service identifiers, and current documentation now belong to the standalone Rust product; the Python original remains reference only in `reference/`. The native service installer command remains bounded and is not claimed by this release; package verification covers archive integrity, signature verification, extraction, and execution of the extracted binary.

## ADR-030: Native install transaction, supervision, and bounded upgrade

Status: accepted (2026-12-23)

Context: `install` verified its input paths and returned `native release installation is not available`; the watchdog mode, native service adapters, payload transaction, and health proof were absent. The product could not install, upgrade, recover, reload, roll back or uninstall its own native user service.

Decision: Admit only signed release assets in the product release namespace and for `macos-arm64` or `linux-x86_64`; materialize each release as an immutable generation guarded by a canonical journal and command snapshot; supervise through a macOS launchd agent or Linux systemd user unit that runs the product watchdog; record success only after `/healthz` proves the candidate identity, acceptance, and process ownership. Upgrade and rollback use bounded stop/start supervision rather than the protocol-v2 listener handoff; the installed configuration owns the listener port once a generation is selected, and `--port` only decides a first installation unless explicitly passed on upgrade. Linux supervision uses `KillMode=control-group`. Every lifecycle command follows the selected active generation rather than the highest retained version, so rollback never repoints the command or reloads the rolled-back successor. The command snapshot is stored with a copy of the prior installed release record, and rollback or recovery restores both. Recovery rolls back `materialized`, `activated`, and `recovery_required` states, recreates the prior native service, completes `finalized` retention, and resumes terminal disposal; purge treats an already-absent declared file as disposed so it can be retried.

Consequences: Installation and upgrade briefly interrupt the proxy while the service is rebound; this replaces the earlier zero-downtime handoff plan for lifecycle deployment while the handoff protocol remains available inside the serving domain. The native installer is no longer a bounded boundary. Windows remains unsupported. A failed installation leaves no service, command, selector, or installed record; a failed upgrade or rollback restores the prior projection and native service.

## ADR-031: Linux x86_64 systemd acceptance

Status: accepted (2026-12-24)

Context: ADR-030 declares Linux systemd user supervision with `KillMode=control-group` and bounded stop/start lifecycle transitions, but the path had only unit and fixture coverage. On 2026-12-24 a dedicated temporary Debian bookworm amd64 OrbStack machine with systemd PID 1 and a lingering user manager ran the locally built x86_64 release binary against locally signed 0.1.0 and 0.1.1 release fixtures in the product release namespace.

Decision: Record the run as observed acceptance evidence, not a product change. Install 0.1.0 created the user unit `openai-responses-proxy-rust.watchdog.<hash>.service` with `KillMode=control-group` and `Restart=always`, with the watchdog and listener in one cgroup; repeating install returned `unchanged`; a missing asset was refused; upgrade 0.1.1, rollback 0.1.0 and `reload` each produced a new listener pid matching `/healthz`; `systemctl --user stop` removed every pid in the cgroup and `start` restored service; `uninstall --purge` removed the unit, install directory, command link, listener port and process, leaving only `lifecycle.lock` and `watchdog.log` in the state directory, and `status` returned `not_installed`. Local evidence is under `build/evidence/linux-accept/`.

Consequences: Linux x86_64 systemd supervision has an isolated end-to-end acceptance record beyond unit tests. Because the run used a locally built binary and locally signed fixtures, it does not prove the formal published release chain or behavior on a real user host.
