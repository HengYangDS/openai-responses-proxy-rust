# Map

The plan and the claims for the whole-app rewrite. The measured state is in the crates and
`rust/PORT_MAP.md`; this file points to the other files and never copies them.

## Goal

A pure Rust standalone product that replaces `src/openai_responses_proxy` of the Python original
(`~/projects/openai-responses-proxy-rust`), which stays in place as reference only. No Python source,
no runtime dependency on the original, and no fallback path remain in this repository.

## ADR index

- ADR-001: Rewrite only the product package in a standalone Rust repository
- ADR-002: One binary for the CLI and the loopback proxy
- ADR-003: Breaking changes are allowed for an essential design
- ADR-004: Compatibility boundary
- ADR-005: Dependency replacements (superseded by ADR-008)
- ADR-006: Targets and toolchain
- ADR-007: Checkpoints and cutover
- ADR-008: Dependency replacements, fixed after research
- ADR-009: Bridge crates are the ported units (superseded by ADR-010)
- ADR-010: The pure Rust workspace crates are the ported units
- ADR-011: Recovery unit size allowance
- ADR-012: Serving side effects stay at the composition boundary
- ADR-013: Lifecycle port boundary and recording adjustments
- ADR-014: CLI port boundary, version alignment, and command owners
- ADR-015: Server listener composition and transport boundary
- ADR-016: Real relay upstream HTTP/HTTPS data transport

## Units

Every unit starts `open`; a session claims a unit here before it starts and marks it `done` with
its gate and replay results. Waves follow ADR-007. Ported code goes into `rust/crates/<unit>`;
gate results come from the local harness in `build/evidence/rust-anything/` (ADR-010).

| Wave | Unit                | Source                                                                                                 | Lines | State                                                                                                                                  |
| ---- | ------------------- | ------------------------------------------------------------------------------------------------------ | ----- | -------------------------------------------------------------------------------------------------------------------------------------- |
| 0    | Root modules        | `src/openai_responses_proxy/` (`product_identity`, `errors`, `json_value`)                             | 163   | done: `rust/crates/runtime/src/{product_identity,errors,json_value}.rs`, gate passed, 192/192 cases                                    |
| 0    | Protocol            | `src/openai_responses_proxy/protocol/`                                                                 | 101   | done: `rust/crates/protocol/src/protocol.rs` and `protocol/`, gate passed, 842/842 cases                                               |
| 0    | Protocol replay     | `src/openai_responses_proxy/protocol/replay/`                                                          | 1195  | done: `rust/crates/protocol/src/replay.rs` and `replay/`, gate passed, 1288/1288 cases                                                 |
| 1    | Protocol recovery   | `src/openai_responses_proxy/protocol/recovery/`                                                        | 446   | done: `rust/crates/protocol/src/recovery.rs` and `recovery/`, gate passed, 1358/1358 cases                                             |
| 1    | Runtime             | `src/openai_responses_proxy/runtime/`                                                                  | 523   | done: `rust/crates/runtime/src/` (`bounded_log`, `config`, `loopback`, ...), gate passed, 898/898 cases                                |
| 2    | Relay               | `src/openai_responses_proxy/relay/`                                                                    | 2956  | done: `rust/crates/relay/src/relay.rs` and `relay/`, gate passed, 660/660 cases; real upstream HTTP/HTTPS and SSE transport in ADR-016 |
| 3    | Serving and handoff | `src/openai_responses_proxy/serving/` and `serving/handoff/` (one piece)                               | 1548  | done: `rust/crates/serving/src/serving.rs` and `serving/`, gate passed, 345/345 cases                                                  |
| 4    | Lifecycle           | `src/openai_responses_proxy/lifecycle/` with `deployment/`, `supervision/`, `transaction/` (one piece) | 6411  | done: `rust/crates/lifecycle/src/lifecycle.rs` and `lifecycle/`, gate passed, 902/902 cases; kept items listed in ADR-013              |
| 5    | CLI                 | `src/openai_responses_proxy/cli/`                                                                      | 951   | done: `rust/crates/cli/src/cli.rs` and `cli/`, gate passed, 187/187 cases; app replay 34/34; boundary in ADR-014                       |

## Harness notes

- `reference/` is gitignored, so `analyze`, `bridge`, `record`, and `diff` run on the local
  harness under `build/evidence/rust-anything/`; each harness crate's `rust-anything.json`
  `root` points to `reference/openai-responses-proxy` for `record` and `diff`.
- `build/evidence/rust-anything/sync.sh` regenerates each harness crate's `src/port.rs` and
  `src/port/` from the tracked `rust/crates/{runtime,protocol,relay,serving,lifecycle,cli}` sources,
  and copies `rust/DECISIONS.md` and `rust/obligations-decisions.toml` to the reference root the
  harness reads size decisions from. Edit the tracked sources, not the harness copies. The local
  `serving-rs` harness was bridged from a temporary copy of the reference where
  `server.Bindings` was renamed `ServerBindings` to pass the bridge's duplicate-name check; the
  local `lifecycle-rs` harness was bridged from a temporary copy where same-named functions and
  duplicate classes were renamed (`command.status`, `generation.path`/`remove`,
  `records.status`, `rollback.status`, `deployment.apply.rollback`, `handoff._runtime_matches`,
  `linux.*`, `macos.*`, `transaction.recover`) to pass the same check; the tracked unit and
  recording root are unchanged. The lifecycle recording fixtures live under
  `/tmp/lifecycle-rec-fixture` with `inputs.jsonl`; its renames and input adjustments are in
  ADR-013. The local `cli-rs` harness was bridged from a temporary copy where the three
  `dispatch` overloads were renamed `dispatch_overload1`..`dispatch_overload3`; its 187 recorded
  cases and app-replay boundary are in ADR-014.
- Records are taken with `OPENAI_RESPONSES_PROXY_RUST_STATE_HOME=/tmp/relay-rec-state` and
  `OPENAI_RESPONSES_PROXY_RUST_HOME=/tmp/relay-rec-data` so the live service is untouched. After the
  `reference/` snapshot changes, a harness crate whose `recorded-from.json` hashes no longer
  match must be re-recorded.
- The harness `src/pyconv.rs` carries a local `$repr` conversion added for `freeze_object`'s
  `mappingproxy` result; `rust-anything refresh` regenerates the file and overwrites it.

## Open questions

- Dependency crates: researched in `rust/research/` and settled in ADR-008.
- Crate layout: settled in ADR-010.
- Original outside this repository: `rust/obligations-source.toml` points at the Python original
  under `reference/openai-responses-proxy` (a local, gitignored copy); verify the entry path
  resolves in each checkout.
- Whether the installed Python service needs a migration path at cutover; the owner decides.

## Out of scope

- `tools/` (repository-only CI, forge, governance, quality, performance, and release tooling).
- `noxfile.py` and the Python packaging and release workflow of the original.
