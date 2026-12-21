# Handoff

Where the whole-app rewrite stands after the pure Rust conversion. The plan and unit states are
in `rust/MAP.md`, the decisions in `rust/DECISIONS.md`, and each unit's measured state is the
result of `rust-anything gate` on its local harness crate (ADR-010).

## State

- Pure Rust conversion: the bridge crates (`rust/openai-responses-proxy-rs`, `rust/protocol-rs`,
  `rust/replay-rs`, `rust/recovery-rs`, `rust/runtime-rs`) and the `rust/app` front door are
  removed. All ported code lives in `rust/crates/{runtime,protocol}`; the repository tracks no
  Python source. The `rust-anything` harnesses moved to the ignored
  `build/evidence/rust-anything/`, with `sync.sh` regenerating them from the tracked sources.
  The workspace `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D
  warnings`, and `cargo test --workspace --locked` pass.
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
  Rust unit tests. Notes: real HTTP/TLS transport is not implemented; `open_request_protocol`
  returns the original's `URLError` for every scheme, matching the recorded cases. The recorded
  cases keep `open_upstream`'s `python_initialized` markers and 2 `// recorded-literal:`
  values (the CPython urllib default header). `recovery` uses ADR-011 (4.5x size allowance).
  The local harness `relay-rs` keeps `python_initialized`-shaped cases; `inputs.jsonl` lines
  61-66 were changed to unqualified `$object` entries and the 660 cases re-recorded.
- CLI: `rust/crates/cli/src/main.rs` is still the scaffold; it renders `--version`, `--help`,
  and a usage refusal only. `rust/app-cases/` (34 cases) was recorded against the original and
  still carries the last report from the removed front door
  (`rust/app-cases/replay-report.md`); replay against the pure Rust binary awaits waves 4 and 5.
- Obligations: `rust-anything obligations . --check` lists 54 blocking entries (49 with no
  recorded case, plus 5 families the ledger cannot prove complete). `rust/obligations.md` records
  the inventory; the owner's bind, attest and waive decisions are still open.

## Next

- Wave 3: task 6.1 `serving` with `serving/handoff` in `openspec/changes/rust-rewrite/tasks.md`
  (after the owner's go-ahead). Record in `build/evidence/rust-anything/serving-rs/`, port into
  `rust/crates/serving`, run `sync.sh`, `diff`, and `gate`.
- Load the `rust-anything` skill (whole-app workflow) before starting a unit.

## Known limits

- `rust-anything map --write` finds no unit at the repository root because `reference/` is
  gitignored; `rust/PORT_MAP.md` is not generated yet.
- `reference/` holds the Python original as a local, gitignored copy; the harnesses under
  `build/evidence/rust-anything/` are local and not derived in CI.
- `runtime` keeps its environment-reading helpers (`home_dir`, `data_dir`, `load`, etc.) out of
  the port; in the pure Rust product they are replaced by the Rust configuration design recorded
  in `rust/DECISIONS.md`, still to be written for the `cli`/`lifecycle` units.
