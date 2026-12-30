# Tasks

- [x] 1. Make `execution::build_recovery` delegate to `input::build_recovery` and delete `try_build`.
- [x] 2. Add protocol tests comparing both public entry points, including malformed dependencies.
- [x] 3. Run `cargo fmt --check`, protocol and listener tests, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `openspec validate --strict` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings.
- [x] 5. Run the full Proof.
