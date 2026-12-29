# Tasks

- [x] 1. Update the `cli.rs` `binary()` helper to clear the environment, set `HOME`, `PATH` and the product home/state variables to a per-call temporary root, and remove the root through a drop guard.
- [x] 2. Run the cli surface tests and confirm they pass and leave no temporary root behind.
- [x] 3. Run `cargo fmt --check`, the workspace tests, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings.
- [x] 5. Run the full Proof.
