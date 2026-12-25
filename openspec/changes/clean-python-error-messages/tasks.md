# Tasks

- [ ] 1. Add `type_name`, `instance_name` and `instance_name_of` to `runtime::json_value` and delete the crate-local copies in protocol, relay, serving and lifecycle.
- [ ] 2. Reword the Python-style error messages in protocol, relay, serving and lifecycle.
- [ ] 3. Add `CONFIGURATION` and `UNKNOWN` to `runtime::errors` and use them in `serving::entrypoint` and `relay::operational_log`.
- [ ] 4. Update the tests that assert the old type names and add a `runtime::json_value::type_name` test covering every value kind.
- [ ] 5. Update `CHANGELOG.md`, run `cargo fmt`, `cargo test`, `cargo clippy` and `ethos lane format --check`.
- [ ] 6. Obtain an independent review and run the full Proof.
