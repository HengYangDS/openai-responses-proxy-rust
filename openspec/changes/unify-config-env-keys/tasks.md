# Tasks

- [x] 1.1 Replace the 20 accessors and the `runtime_environment()` list with one `ENVIRONMENT_KEYS` table and `environment_key(field)` in `runtime/src/config.rs`.
- [x] 1.2 Derive `runtime_spec::project()` and all remaining callers from the table, with a test that the projected environment covers every key in the table.
- [x] 1.3 Run format, lint, and the test suite.
