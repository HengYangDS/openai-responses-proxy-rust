# Tasks

- [x] 1. Remove `XDG_BIN_HOME` handling and the `is_true`/`expand_user` helpers from `command::path` and the `environment` parameter.
- [x] 2. Update the `context.rs` caller to the new signature.
- [x] 3. Update the unit tests for the fixed command path.
- [x] 4. Run `cargo fmt --check`, the lifecycle tests, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `openspec validate --strict` and `ethos lane format --check`.
- [x] 5. Obtain an independent review and resolve its findings.
- [x] 6. Run the full Proof.
