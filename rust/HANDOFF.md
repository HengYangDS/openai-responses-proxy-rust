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

- Wave 1: task 4.2 `runtime` and task 4.3 `app wire` in
  `openspec/changes/rust-rewrite/tasks.md`.
- Load the `rust-anything` skill (whole-app workflow) before starting a unit.

## Known limits

- `rust-anything map --write` finds no unit at the repository root because `reference/` is
  gitignored; `rust/PORT_MAP.md` is not generated yet.
- `reference/` holds the Python original as a local, gitignored copy.
