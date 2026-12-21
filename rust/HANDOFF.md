# Handoff

Where the whole-app rewrite stands during wave 1. The plan and unit states are in
`rust/MAP.md`, the decisions in `rust/DECISIONS.md`, and each unit's measured state is the
result of `rust-anything gate` on its crate.

## State

- Wave 0 is done: root modules (`rust/openai-responses-proxy-rs`, 192/192 cases), `protocol`
  (`rust/protocol-rs`, 842/842), `protocol/replay` (`rust/replay-rs`, 1288/1288). Every gate
  passed.
- Wave 1, task 4.1 is done: `protocol/recovery` (`rust/recovery-rs`, 1358/1358 cases, gate
  passed). `protocol-rs` and `replay-rs` were re-gated after exposing the helpers that
  `recovery-rs` uses.
- Wave 1, task 4.2 is done: `runtime` (`rust/runtime-rs`, 898/898 cases, 147 fresh and 200
  perturbed held-out inputs, gate passed). Notes: `opener` is kept in Python because it returns
  a `urllib.request.OpenerDirector` instance, which would cross the bridge as plain data;
  `connect_reset_on_close`'s recorded cases are all error paths (non-`Request` inputs), so the
  real socket behavior belongs to the pure Rust loopback client in a later wave; `redact`'s
  `\w` uses `char::is_alphanumeric()`, an approximation of Python's `\w` (documented in
  `port/redact.rs`); `rotate`'s recording only reaches missing and non-regular paths, so real
  rotation is covered by Rust unit tests in `port/rotate.rs`.
- Front door: `rust/app` builds, and `rust-anything app replay .` passes 34/34 with fallback
  rate 100% (34/34 cases still answered by the original). The last report is
  `rust/app-cases/replay-report.md`.
- Wiring: `app wire` on this CLI front door takes whole commands only, and the wave 0 units
  are helper libraries that answer no recorded command on their own (the root command's cases
  need the `cli` help formatting and version resolution from `cli/application.py`). Nothing is
  wired yet, so the fallback rate has not changed. Wire each unit with the commands that call
  it in waves 4 and 5.
- Obligations: `rust-anything obligations . --check` lists 48 blocking uncovered entries
  (commands, flags, env, error paths, routes). `rust/obligations.md` records the inventory;
  the owner's bind, attest and waive decisions are still open.

## Next

- Wave 1: task 4.3 `app wire` and `app replay` in `openspec/changes/rust-rewrite/tasks.md`.
- Load the `rust-anything` skill (whole-app workflow) before starting a unit.

## Known limits

- `rust-anything map --write` finds no unit at the repository root because `reference/` is
  gitignored; `rust/PORT_MAP.md` is not generated yet.
- `reference/` holds the Python original as a local, gitignored copy.
