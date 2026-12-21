# Tasks: screen-surface

## 1. Presentation modules

- [x] 1.1 Add `rust/crates/cli/src/presentation.rs` and render `--version`, `--help` and the usage
      refusal through it from `rust/crates/cli/src/main.rs`; done when `cargo test` passes and the
      scan reports no gap on `rust/crates/cli/src/`.
- [x] 1.2 Add `rust/app/src/presentation.rs` and route the unavailable-original diagnostic in
      `rust/app/src/original.rs` through it; done when the scan reports no `structured-logging` gap
      on `rust/app/src/`.
- [x] 1.3 Rebuild `rust/app` and run `rust-anything app replay . --build
      rust/app/target/debug/openai-responses-proxy`; done when it passes 34/34 with fallback rate
      100%.

## 2. Verification

- [x] 2.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -D warnings` and
      `cargo test --workspace --locked`; done when all pass.
- [x] 2.2 Run the ETHOS screen-gap scan on this lane and `openspec validate screen-surface
      --strict`; done when the scan reports no `screen-output` or `structured-logging` gap and
      validation passes.

## 3. Deferred declaration

- [ ] 3.1 After the ETHOS pin moves to 0.2.0-beta.18 or later, add `[screen]` `modules =
      ["rust/crates/cli/src/presentation.rs", "rust/app/src/presentation.rs"]` to
      `.ethos/profile.toml`; done when `ethos status` accepts the profile and the scan reports no
      gap naming those paths. The pinned 0.2.0-beta.17 rejects `[screen]` as `extra_forbidden:screen`.

## 4. Closeout

- [ ] 4.1 Archive the Change and land on `dev`.
