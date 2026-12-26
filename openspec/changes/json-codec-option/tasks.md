# Tasks

- [x] 1. Change the JSON decoder functions and private helpers to return `Option` and remove the two `result_unit_err` expectations.
- [x] 2. Update the callers in `protocol` and `relay` to use `Option` directly.
- [x] 3. Run `cargo fmt`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [ ] 4. Obtain an independent review and resolve its findings.
- [ ] 5. Run the full Proof.
