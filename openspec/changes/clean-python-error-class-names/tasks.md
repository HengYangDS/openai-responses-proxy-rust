# Tasks

- [x] 1.1 Rewrite `runtime::errors` with the product error class constants and the `labelled`, `class_of`, `is_class` and `message_of` helpers; drop the unused Python class tables.
- [x] 1.2 Give `protocol` the `runtime` dependency, record the dependency direction in the architecture test and workspace docs, and replace the protocol Python class names and prefix strips with the shared constants and helpers.
- [x] 1.3 Replace the Python class names and duplicated classifiers in `relay`, `serving`, `lifecycle` and `cli` with the shared constants and helpers.
- [x] 1.4 Update the tests that assert on the old class names and confirm no Python error class name remains in `rust/crates`.
- [x] 1.5 Run the format, lint, test, and full Proof gates.
