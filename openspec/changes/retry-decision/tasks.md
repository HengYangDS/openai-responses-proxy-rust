# Tasks

- [x] 1. Add `exchange_decision.rs` with the pure decision types, `decide`, and unit tests for the HTTP and transport ladders.
- [x] 2. Rewrite `http_error` and `transport_error` to build the decision state and outcome, call `decide`, and execute each action with the existing side effects and decline re-entry.
- [x] 3. Run `cargo fmt --check`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [ ] 4. Obtain an independent review and resolve its findings.
- [ ] 5. Run the full Proof.
