# Tasks

## 1. Decisions and research

- [x] 1.1 Research each dependency replacement against primary sources and write `rust/research/cyclopts.md`, `rust/research/psutil.md`, `rust/research/certifi.md`, `rust/research/filelock.md`, and `rust/research/rich.md`; verify each file names the chosen crate, its version, and the semantic traps
- [x] 1.2 Record the original's behavior with `rust-anything app record` into `rust/app-cases/`; verify `rust-anything app replay` reports 100% passed on the original

## 2. Front door

- [x] 2.1 Scaffold the Rust front door with `rust-anything app front-door` and replay; verify replay passes 100% with fallback rate 100%
- [ ] 2.2 List uncovered obligations with `rust-anything obligations --evidence` and record the cases that exercise them; verify the inventory lists the product's commands, flags, routes, environment variables, and error paths (state in `rust/obligations.md`; routes await owner attestation at 9.3)

## 3. Wave 0: root modules, protocol, protocol replay

- [x] 3.1 Port the root modules (`product_identity`, `errors`, `json_value`) through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 3.2 Port `protocol` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 3.3 Port `protocol/replay` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 3.4 Verify the wave 0 port: the code sits in `rust/crates/protocol` and `rust/crates/runtime`, the workspace `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D warnings`, and `cargo test --workspace --locked` pass, and the local harness gates report 192/192, 842/842, 1288/1288, and 1358/1358 (recorded in `rust/HANDOFF.md`)

## 4. Wave 1: protocol recovery and runtime

- [x] 4.1 Port `protocol/recovery` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 4.2 Port `runtime` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 4.3 Verify the wave 1 port: `protocol/recovery` and `runtime` sit in `rust/crates/protocol` and `rust/crates/runtime`, the workspace `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D warnings`, and `cargo test --workspace --locked` pass, and the local harness gates report 1358/1358 and 898/898 (recorded in `rust/HANDOFF.md`)

## 5. Wave 2: relay

- [x] 5.1 Port `relay` into `rust/crates/relay` using the local harness (`record`, `diff`, and `gate`); verify gate passes
- [x] 5.2 Verify the wave 2 port: the workspace `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D warnings`, and `cargo test --workspace --locked` pass, and the harness gate result is recorded in `rust/HANDOFF.md`

## 6. Wave 3: serving and handoff

- [x] 6.1 Port `serving` with `serving/handoff` as one piece into `rust/crates/serving` using the local harness (`record`, `diff`, and `gate`); verify gate passes
- [x] 6.2 Verify the wave 3 port: the workspace checks pass and the harness gate result is recorded in `rust/HANDOFF.md`

## 7. Wave 4: lifecycle

- [x] 7.1 Port `lifecycle` with `deployment`, `supervision`, and `transaction` as one piece into `rust/crates/lifecycle` using the local harness (`record`, `diff`, and `gate`); verify gate passes
- [x] 7.2 Verify the wave 4 port: the workspace checks pass and the harness gate result is recorded in `rust/HANDOFF.md`

## 8. Wave 5: CLI

- [x] 8.1 Port `cli` into `rust/crates/cli` using the local harness (`record`, `diff`, and `gate`); verify gate passes
- [x] 8.2 Verify the wave 5 port: the workspace checks pass, the harness gate passes, and `rust-anything app replay` against the pure Rust binary passes 100% of `rust/app-cases/`

## 9. Proof

- [x] 9.1 Run `rust-anything app shadow` against the original over live traffic; verify mismatches are reviewed and closed
- [x] 9.2 Verify the pure Rust binary replays `rust/app-cases/` 100% with no fallback path, and that `git ls-files` tracks no Python source
- [x] 9.3 Run `rust-anything obligations --check` and resolve every blocker through cases or owner decisions; verify it lists nothing (27 bindings, 22 waivers under ADR-017..023, and 5 family attestations under ADR-024..028; `--check` exits 0)
- [x] 9.4 Run the `rust-format`, `rust-lint`, and `rust-test` proof gates and `openspec validate rust-rewrite --strict`; verify all pass
- [x] 9.5 Wire relay upstream HTTP/HTTPS requests, response bodies, SSE streaming, and error-body relay end to end; verify the relay/serving/lifecycle/cli gates, workspace tests, and loopback upstream integration pass
