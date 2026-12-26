# Tasks

- [x] 1. Add `ProductError` and the `Result<T>` alias to `runtime::errors`; remove the string-parsing helpers.
- [x] 2. Replace `Result<T, String>` with `errors::Result<T>` and update error construction in every crate.
- [x] 3. Update error consumers, trait and callback signatures, and tests.
- [x] 4. Run `cargo fmt`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 5. Obtain an independent review and resolve its findings.
- [ ] 6. Run the full Proof.
