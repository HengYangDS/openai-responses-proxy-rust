# Tasks

- [x] 1. Return early from `operational_log::log` in unit-test builds (`cfg!(test)`) before redaction, file append and stderr echo.
- [x] 2. Reproduce with a temporary `HOME`: run `provider_bound_degradation_swaps_in_the_sanitized_body` and confirm no `Library/Logs` file is created and no log line is printed.
- [x] 3. Run `cargo fmt --check`, the relay and cli tests, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings.
- [ ] 5. Run the full Proof.
