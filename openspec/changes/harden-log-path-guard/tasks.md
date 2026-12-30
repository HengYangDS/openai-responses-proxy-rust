# Tasks

- [ ] 1. Make relay settings record the explicit `PROXY_LOG` path and return `None` from `proxy_log_path()` when it is absent.
- [ ] 2. Remove the `cfg!(test)` guard from `operational_log::log` and return when no log path is configured.
- [ ] 3. Add the unconfigured-writes-nothing and injected-path-writes tests, serialised with the settings test.
- [ ] 4. Run `cargo fmt --check`, relay tests, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `openspec validate --strict` and `ethos lane format --check`.
- [ ] 5. Obtain an independent review and resolve its findings.
- [ ] 6. Run the full Proof.
