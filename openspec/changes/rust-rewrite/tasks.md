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
- [x] 3.4 Verify the wave 0 front door: `app wire` refuses the helper units in the CLI front door (it wires whole commands only), so run `app replay` and verify it passes 100% with the fallback rate unchanged at 100% (recorded in `rust/HANDOFF.md`); wire each unit with the commands that call it in later waves

## 4. Wave 1: protocol recovery and runtime

- [x] 4.1 Port `protocol/recovery` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 4.2 Port `runtime` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [x] 4.3 Verify the wave 1 front door: `app wire` refuses the helper units in the CLI front door (it wires whole commands only), so run `app replay --build rust/app/target/debug/openai-responses-proxy` and verify it passes 34/34 with the fallback rate unchanged at 100% (recorded in `rust/HANDOFF.md`); wire each unit with the commands that call it in later waves

## 5. Wave 2: relay

- [ ] 5.1 Port `relay` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [ ] 5.2 Wire `relay` with `app wire` and replay; verify replay passes 100% and the fallback rate decreased

## 6. Wave 3: serving and handoff

- [ ] 6.1 Port `serving` with `serving/handoff` as one piece through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [ ] 6.2 Wire `serving` with `app wire` and replay; verify replay passes 100% and the fallback rate decreased

## 7. Wave 4: lifecycle

- [ ] 7.1 Port `lifecycle` with `deployment`, `supervision`, and `transaction` as one piece through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [ ] 7.2 Wire `lifecycle` with `app wire` and replay; verify replay passes 100% and the fallback rate decreased

## 8. Wave 5: CLI

- [ ] 8.1 Port `cli` through `bridge`, `record`, `diff`, and `gate`; verify gate passes
- [ ] 8.2 Wire `cli` with `app wire` and replay; verify replay passes 100% and the fallback rate is 0

## 9. Lift and proof

- [ ] 9.1 Run `rust-anything app shadow` against the original over live traffic; verify mismatches are reviewed and closed
- [ ] 9.2 Run `rust-anything app lift` and verify the pure Rust binary replays 100%
- [ ] 9.3 Run `rust-anything obligations --check` and resolve every blocker through cases or owner decisions; verify it lists nothing
- [ ] 9.4 Run the `rust-format`, `rust-lint`, and `rust-test` proof gates and `openspec validate rust-rewrite --strict`; verify all pass
