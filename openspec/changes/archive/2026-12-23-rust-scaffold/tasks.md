# Tasks

## 1. Workspace scaffold

- [x] 1.1 Create the Cargo workspace under `rust/` with the six member crates and the declared dependency direction; verify `cargo metadata --manifest-path rust/Cargo.toml --no-deps --format-version 1` lists all members and `cargo build --manifest-path rust/Cargo.toml --workspace --locked` exits 0
- [x] 1.2 Add `.gitignore` for `rust/target/` and commit `rust/Cargo.lock`; verify `cargo build --manifest-path rust/Cargo.toml --workspace --locked --offline` exits 0
- [x] 1.3 Implement the product identity in `rust/crates/runtime` and the `--version` / `--help` front door in `rust/crates/cli`; verify `rust/target/debug/openai-responses-proxy --version` prints `openai-responses-proxy 0.1.0-alpha.0` and `--help` lists the seven public commands
- [x] 1.4 Add the workspace version agreement test and a crate boundary test; verify `cargo test --manifest-path rust/Cargo.toml --workspace --locked` exits 0

## 2. Toolchain and quality gates

- [x] 2.1 Record the Rust toolchain floor in `rust/Cargo.toml` (`edition = "2024"`, `rust-version = "1.100"`); verify `cargo metadata --manifest-path rust/Cargo.toml --format-version 1 --no-deps` reports `rust_version` `1.100`
- [x] 2.2 Declare the `rust-format`, `rust-lint`, and `rust-test` proof gates in `.ethos/profile.toml`; verify `ethos prove --gate rust-format --json`, `ethos prove --gate rust-lint --json`, and `ethos prove --gate rust-test --json` (with `--execute` and the session actor) each report verdict `pass`
- [x] 2.3 Document the workspace layout, toolchain floor, and gate commands in `README.md`; verify the documented `mise run check` and `cargo test --manifest-path rust/Cargo.toml --workspace --locked` commands run as written

## 3. Integration

- [x] 3.1 Validate the change with `openspec validate rust-scaffold --strict` and confirm `ethos lane format --check --json` reports no formatting gap
