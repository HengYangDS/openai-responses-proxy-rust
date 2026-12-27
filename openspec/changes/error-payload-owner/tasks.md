# Tasks

- [x] 1. Add `recovery_exhausted_payload` and `stream_pre_content_exhausted_payload` to `protocol::protocol` with exact-JSON tests, and delete both old `exhausted_payload` functions.
- [x] 2. Replace the `live_response` and `replay_response` aliases with one `protocol` import in the relay error-payload modules and update the two exhaustion callers.
- [x] 3. Run `cargo fmt --check`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings.
- [ ] 5. Run the full Proof.
