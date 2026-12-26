# Tasks

- [ ] 1. Add `ProductError` and the `Result<T>` alias to `runtime::errors`; remove the string-parsing helpers.
- [ ] 2. Replace `Result<T, String>` with `errors::Result<T>` and update error construction in every crate.
- [ ] 3. Update error consumers, trait and callback signatures, and tests.
- [ ] 4. Update `CHANGELOG.md`, run `cargo fmt`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [ ] 5. Obtain an independent review and run the full Proof.
