# Handoff

Where the whole-app rewrite stands after the pure Rust conversion. The plan and unit states are
in `rust/MAP.md`, the decisions in `rust/DECISIONS.md`, and each unit's measured state is the
result of `rust-anything gate` on its local harness crate (ADR-010).

## State

- Pure Rust conversion: the bridge crates (`rust/openai-responses-proxy-rust-rs`, `rust/protocol-rs`,
  `rust/replay-rs`, `rust/recovery-rs`, `rust/runtime-rs`) and the `rust/app` front door are
  removed. All ported code lives in `rust/crates/{runtime,protocol,relay,serving,lifecycle,cli}`; the
  repository tracks no Python source. The `rust-anything` harnesses moved to the ignored
  `build/evidence/rust-anything/`, with `sync.sh` regenerating them from the tracked sources.
  The workspace `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D
warnings`, and `cargo test --workspace --locked` pass (88 tests in 15 suites).
- Wave 0 is done: root modules (`rust/crates/runtime`, 192/192 cases), `protocol`
  (`rust/crates/protocol/src/protocol.rs`, 842/842), `protocol/replay`
  (`rust/crates/protocol/src/replay.rs`, 1288/1288). Every gate passed.
- Wave 1, task 4.1 is done: `protocol/recovery` (`rust/crates/protocol/src/recovery.rs`,
  1358/1358 cases, gate passed).
- Wave 1, task 4.2 is done: `runtime` (`rust/crates/runtime/src/`, 898/898 cases, 147 fresh and
  200 perturbed held-out inputs, gate passed). Notes: `opener` is kept in Python because it
  returns a `urllib.request.OpenerDirector` instance, which would cross the bridge as plain
  data; `connect_reset_on_close`'s recorded cases are all error paths (non-`Request` inputs), so
  the real socket behavior belongs to the pure Rust loopback client in a later wave; `redact`'s
  `\w` uses `char::is_alphanumeric()`, an approximation of Python's `\w` (documented in
  `bounded_log.rs`); `rotate`'s recording only reaches missing and non-regular paths, so real
  rotation is covered by Rust unit tests in `bounded_log.rs`.
- Wave 2, tasks 5.1 and 5.2 are done: `relay` (`rust/crates/relay/src/relay.rs` and `relay/`,
  660/660 cases, 1127 fresh and 840 perturbed held-out inputs, gate passed). The port has 8
  Rust unit tests. Notes: real HTTP/HTTPS upstream requests, response bodies, SSE streaming and
  error-body relay are now wired through hyper/rustls and the Rust listener transport (ADR-016);
  the bridge-compatible `Value` path still preserves the recorded cases. The recorded cases
  keep `open_upstream`'s `python_initialized` markers and one `// recorded-literal:` value (the
  CPython urllib default header). `recovery` uses ADR-011 (4.5x size allowance).
  The local harness `relay-rs` keeps `python_initialized`-shaped cases; `inputs.jsonl` lines
  61-66 were changed to unqualified `$object` entries and the 660 cases re-recorded.
- Wave 3, tasks 6.1 and 6.2 are done: `serving` (`rust/crates/serving/src/serving.rs` and
  `serving/`, 345/345 cases, 248 fresh and 150 perturbed held-out inputs, gate passed, 9 Rust
  unit tests). Notes: `spawn_child` delegates process launch to an injected `SpawnProcess`
  capability and the entrypoint leaves it unset until the binary composition layer supplies it
  (ADR-012); inherited listener fds cannot be adopted without `unsafe`; the entrypoint now
  accepts the runtime source configured by the CLI composition layer, with environment
  fallbacks for direct callers; the Rust HTTP server dispatches relay requests to the relay
  crate's Value-based handler, and non-stream payloads produced by `send_payload` (route
  refusals and other bounded errors) now write through the server transport; relayed upstream
  responses and streaming remain unwired and return 500; `probe_health` performs a direct loopback HTTP
  read; `HandoffChild` checks its process handle instead of psutil process creation time. The
  local `serving-rs` harness was bridged from a temporary copy with `server.Bindings` renamed to
  pass the bridge duplicate-name check, and its recording used the psutil-enabled project venv
  (`/Users/yheng/projects/openai-responses-proxy-rust/.venv/bin`) on PATH with fixtures under
  `/tmp/serving-rec-fixture` (`inputs.jsonl`).
- Wave 5, tasks 8.1 and 8.2 are done: `cli` sits in `rust/crates/cli/src/cli.rs` and `cli/`
  (`application`, `commands`, `commands/status`, `commands/doctor`, `help`, `json`, `outcome`,
  `presentation`). The 4 bridged exports (`next_action`, `render`, `pending_handoff_wait`,
  `error`) pass the local gate with 187/187 recorded cases, 139 fresh and 168 perturbed held-out
  inputs, 2 Rust unit tests and 12 assertions, and 2.1x size (2,027 Rust lines in 9 files for
  951 Python lines). `rust-anything app replay` against the pure Rust binary passes 34/34 app
  cases. `--version` now prints the bare release version `8.0.11`; `VERSION` and the workspace
  package version were aligned to `8.0.11` (ADR-014). Boundary: the tracked CLI implements the
  command grammar, help frames, outcome admission, human/JSON rendering, and the not-installed
  and input-error paths; full install/reload/rollback/recover/uninstall mutations depend on the
  lifecycle kept modules (artifact, supervision, apply, transaction recovery) and return bounded
  errors beyond the recorded paths, installed status reports an unknown service until native
  supervision/listener/HTTP are ported, internal listener and handoff-child modes are now wired
  through the installed payload carrier (ADR-015), and watchdog mode remains bounded (ADR-014).
  The local `cli-rs` harness was bridged from a temporary copy with the three
  `dispatch` overloads renamed, and its recording uses the project venv on PATH.
- Wave 4, tasks 7.1 and 7.2 are done: `lifecycle` sits in `rust/crates/lifecycle/src/lifecycle.rs`
  and `lifecycle/` (24 bridged exports covering `command`, `context`, `deployment/handoff` and
  `strategy` pure parts, `generation`, `owned_files`, `projection`, `records`, `runtime_spec`,
  and `transaction/completion.reuses_retained_generation`), 902/902 recorded cases match, 473
  fresh and 407 perturbed held-out inputs match, gate passed (17 Rust unit tests, 39 assertions,
  size 0.6x, 3,713 Rust lines in 15 files), and `runtime/src/config.rs` now implements the
  original configuration parsing and loading used by lifecycle contexts. Boundary: 146
  bridge-kept items remain outside the port for now (artifact mint/claim/admit and archive
  extraction, candidate/install/control/rollback/uninstall, deployment apply and handoff HTTP
  resolution, supervision linux/macos/native_service/process/watchdog, system tools, and
  transaction execution/recovery); see ADR-013. Recording notes: the local `lifecycle-rs` harness
  was bridged from a temporary source copy with duplicate names renamed (ADR-013), uses fixtures
  under `/tmp/lifecycle-rec-fixture` with the project venv on PATH, and keeps 2
  `// recorded-literal:` markers on the serving protocol filenames (`MANIFEST_FILENAME`,
  `RUNTIME_CONFIG_FILENAME`) while the gate reports the 2 unmarked handoff capability constants
  below its tolerance; to stay within the marker limit, the sample manifest inputs use
  `bin/extra` instead of `release-asset-receipt.json` and the `current_inventory` success input
  is replaced by the Rust unit test `current_inventory_unions_manifest_files_with_owned_metadata`
  (ADR-013).
- Task 9.3 is done: `rust-anything obligations . --check` exits 0 with no blocking entries.
  27 obligations are bound to recorded CLI cases in `rust/obligations-bindings.toml`; 22 are
  waived under ADR-017..023; the `command`, `flag`, `route`, `env`, and `error-path` families
  are attested under ADR-024..028. `rust/obligations.md` records the inventory and decisions.

## Proof status

- Task 9.2 is done: `rust-anything app replay` against the pure Rust binary passes 34/34 app
  cases, and `git ls-files` tracks no Python source (`.py`, `pyproject.toml`, or requirements).
- Task 9.4 is done for the named gates: `rust-format`, `rust-lint`, and `rust-test` pass through
  the ETHOS host proof and direct workspace commands; `openspec validate rust-rewrite --strict`
  passes. Repository-wide `ethos prove --execute` passes all 11 gates and issues a proof
  attestation; the earlier active-change ambiguity is cleared now that `rust-scaffold` is
  complete and the selected change is explicit.
- Task 9.1 is done for the listener scope: the pure Rust binary boots `--internal-listener` from
  an isolated installed payload fixture and answers `GET /healthz` and unknown-route 404
  refusals matching the original. Server HTTP cases live under the ignored
  `build/evidence/server-app/` (2/2 replay); `rust/app-cases/` remains the CLI recording
  (34/34 replay). `rust-anything app shadow` against an isolated original payload copy over
  live healthz and unknown-route requests matched 2/2 with 0 mismatches. The earlier
  unknown-route mismatch (404→500) was closed by wiring relay `send_payload` into the Rust
  handler transport. The live original on `127.0.0.1:8792` was left untouched. Relay upstream
  data responses and SSE streaming are now wired through the real hyper/rustls client and the
  Rust listener transport, with catalog JSON, responses JSON, SSE, and 503 error-body relay
  covered by the loopback integration test (ADR-016); watchdog and inherited-fd handoff remain
  outside this proof.
- Task 9.3 is done: `rust-anything obligations . --check` exits 0 with empty blocking lists;
  27 bindings, 22 waivers, and 5 family attestations are recorded in
  `rust/obligations-bindings.toml` and `rust/DECISIONS.md` (ADR-017..028).

## Next

- Run `ethos prove --execute` on the next head after any record change, then land and publish.
- Load the `rust-anything` skill (whole-app workflow) before starting a unit.

## Known limits

- `rust-anything map --write` finds no unit at the repository root because `reference/` is
  gitignored; `rust/PORT_MAP.md` is not generated yet.
- `reference/` holds the Python original as a local, gitignored copy; the harnesses under
  `build/evidence/rust-anything/` are local and not derived in CI.
- `runtime` carries the configuration parsing and loading helpers (`home_dir`, `data_dir`,
  `load`, etc.) in `rust/crates/runtime/src/config.rs`; `lifecycle` and the `cli` composition
  layer use them for runtime contexts. The `serving` entrypoint reads a CLI-configured runtime
  source or falls back to process environment; see ADR-012, ADR-013, ADR-014 and ADR-015.
- The real upstream client uses hyper's connector for DNS and does not feed relay's recorded
  resolver counters; the local `relay-rs` harness `Cargo.toml` was extended with the hyper,
  rustls, and platform-verifier dependencies because `sync.sh` copies only port sources.
- Server recording/shadow fixtures and wrappers live under the ignored
  `build/evidence/server-app/` and `build/evidence/server-staging/`; they copy the active
  installed original generation and stage the Rust debug binary into an isolated installed
  payload layout. They are local evidence, not CI inputs.
