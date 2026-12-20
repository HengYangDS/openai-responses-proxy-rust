# Map

The plan and the claims for the whole-app rewrite. The measured state is in the crates and
`rust/PORT_MAP.md`; this file points to the other files and never copies them.

## Goal

A pure Rust standalone product that replaces `src/openai_responses_proxy` of the Python original
(`~/projects/openai-responses-proxy`), which stays in place as reference only. No Python source,
no runtime dependency on the original, and no fallback path remain in this repository.

## ADR index

- ADR-001: Rewrite only the product package in a standalone Rust repository
- ADR-002: One binary for the CLI and the loopback proxy
- ADR-003: Breaking changes are allowed for an essential design
- ADR-004: Compatibility boundary
- ADR-005: Dependency replacements
- ADR-006: Targets and toolchain
- ADR-007: Checkpoints and cutover

## Units

Every unit starts `open`; a session claims a unit here before it starts and marks it `done` with
its gate and replay results. Waves follow ADR-007.

| Wave | Unit | Source | Lines | State |
| --- | --- | --- | --- | --- |
| 0 | Root modules | `src/openai_responses_proxy/` (`product_identity`, `errors`, `json_value`) | 163 | open |
| 0 | Protocol | `src/openai_responses_proxy/protocol/` | 101 | open |
| 0 | Protocol replay | `src/openai_responses_proxy/protocol/replay/` | 1195 | open |
| 1 | Protocol recovery | `src/openai_responses_proxy/protocol/recovery/` | 446 | open |
| 1 | Runtime | `src/openai_responses_proxy/runtime/` | 523 | open |
| 2 | Relay | `src/openai_responses_proxy/relay/` | 2956 | open |
| 3 | Serving and handoff | `src/openai_responses_proxy/serving/` and `serving/handoff/` (one piece) | 1548 | open |
| 4 | Lifecycle | `src/openai_responses_proxy/lifecycle/` with `deployment/`, `supervision/`, `transaction/` (one piece) | 6411 | open |
| 5 | CLI | `src/openai_responses_proxy/cli/` | 951 | open |

The scaffold workspace already holds the six package crates under `rust/crates/`:
`runtime`, `protocol`, `relay`, `serving`, `lifecycle`, `cli`. The first `bridge` records how a
unit crate maps onto them (see open questions).

## Open questions

- Dependency crates: `cyclopts` (`clap`), `psutil`, `certifi`, `filelock`, `rich`; research each
  into `rust/research/<topic>.md` before porting a unit that uses it.
- Bridge crate layout: `bridge` defaults to `rust/<unit>-rs`; decide whether unit crates replace
  the scaffold crates under `rust/crates/` or sit beside them.
- Original outside this repository: `rust/obligations-source.toml` points at the Python original
  so `obligations`, `--check`, and `app lift` can read it; verify that the entry path resolves.
- Whether the installed Python service needs a migration path at cutover; the owner decides.

## Out of scope

- `tools/` (repository-only CI, forge, governance, quality, performance, and release tooling).
- `noxfile.py` and the Python packaging and release workflow of the original.
