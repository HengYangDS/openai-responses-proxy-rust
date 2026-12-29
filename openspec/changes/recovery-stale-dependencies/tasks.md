# Tasks

- [x] 1. Return remapped dependencies from `execution::compact_request` and `execution::recover_dialogue`.
- [x] 2. Store returned dependencies into `exchange.input_dependencies` after compaction, dialogue and capacity recovery in the relay.
- [x] 3. Bounds-check retained indices in `execution::try_build` and return `INDEX_OUT_OF_RANGE`.
- [x] 4. Add regression tests for the recovery tuple dependencies and the bounds error.
- [x] 5. Run `cargo fmt --check`, the workspace tests, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [ ] 6. Obtain an independent review and resolve its findings.
- [ ] 7. Run the full Proof.
