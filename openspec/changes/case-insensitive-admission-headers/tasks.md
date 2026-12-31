# Tasks

- [x] 1.1 Add failing unit tests in `admission.rs` for lowercase and mixed-case `host` admission and for lowercase and mixed-case browser-header refusal.
- [x] 1.2 Route `Host` and browser-header name matching through the shared case-folding lookup in `upstream_handlers.rs`.
- [ ] 1.3 Run `cargo fmt --check`, `cargo test`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [ ] 1.4 Obtain an independent review and resolve its findings.
- [ ] 1.5 Run the full Proof.
