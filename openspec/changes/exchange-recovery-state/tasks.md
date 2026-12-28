# Tasks

- [x] 1. Change `open_upstream` to take `exchange: &mut Exchange`, update its internals and the `responses.rs` caller to pass `&mut exchange_value`.
- [x] 2. Add a listener regression test: mock upstream returns 400 `invalid_encrypted_content` for a body with `encrypted_content` and 200 for the sanitized retry; assert `/healthz` shows `provider_bound_content_recovery_attempts=1` and `provider_bound_content_recovery_accepted=1`.
- [x] 3. Run `cargo fmt --check`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings.
- [x] 5. Run the full Proof.
