# Tasks

- [x] 1.1 Add `rust/deny.toml` matching the supported targets and the existing dependency graph.
- [x] 1.2 Pin `cargo-deny 0.22.3` in `.config/mise/config.toml` and regenerate `.config/mise/mise.lock`.
- [x] 1.3 Add the `cargo deny` supply check to `.config/ci/parameters.toml` and regenerate `.github/workflows/ci.yml`.
- [x] 1.4 Run `cargo deny check` for the locked workspace and verify the generated workflow check.
