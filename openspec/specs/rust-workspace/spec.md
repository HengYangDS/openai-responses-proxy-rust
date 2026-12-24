# rust-workspace Specification

## Purpose

The Rust workspace builds the `openai-responses-proxy-rust` executable from crates that keep the product's dependency direction, and its quality gates prove formatting, lint, and tests before any change lands.

## Requirements

### Requirement: Product executable identity

The workspace SHALL build one executable named `openai-responses-proxy-rust`. The executable SHALL report the version held in the repository `VERSION` file and SHALL list the public commands when asked.

#### Scenario: Version matches the repository version file

- **WHEN** `openai-responses-proxy-rust --version` runs
- **THEN** it prints `openai-responses-proxy-rust <version>`, where `<version>` equals the trimmed content of the repository `VERSION` file, and exits with status 0

#### Scenario: Help lists the public commands

- **WHEN** `openai-responses-proxy-rust --help` runs
- **THEN** it exits with status 0 and names `install`, `status`, `doctor`, `recover`, `reload`, `rollback`, and `uninstall`

### Requirement: Locked workspace build

The workspace SHALL build from a committed lockfile, and its package version SHALL equal the repository `VERSION` file.

#### Scenario: Locked build succeeds

- **WHEN** `cargo build --manifest-path rust/Cargo.toml --workspace --locked` runs from the repository root
- **THEN** it exits with status 0 and writes `rust/target/debug/openai-responses-proxy-rust`

#### Scenario: Workspace version agrees with the version file

- **WHEN** `cargo test --manifest-path rust/Cargo.toml --workspace --locked` runs
- **THEN** a test passes that compares the workspace package version with the trimmed content of the `VERSION` file

### Requirement: Rust quality gates

The repository SHALL declare ETHOS proof gates `rust-format`, `rust-lint`, and `rust-test` that run the Rust formatter check, clippy with warnings denied, and the workspace tests.

#### Scenario: Static quality gate passes

- **WHEN** `ethos prove --gate rust-format --json` or `ethos prove --gate rust-lint --json` runs on a formatted, warning-free workspace
- **THEN** `rust-format` runs `cargo fmt --check` and `rust-lint` runs `cargo clippy --workspace --all-targets -- -D warnings` against `rust/Cargo.toml`, and each proof verdict is `pass`

#### Scenario: Test gate passes

- **WHEN** `ethos prove --gate rust-test --json` runs on a passing workspace
- **THEN** `rust-test` runs `cargo test --workspace --locked` against `rust/Cargo.toml` and the proof verdict is `pass`
