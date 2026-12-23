# openai-responses-proxy-rust

Local compatibility proxy for third-party OpenAI Responses APIs, rewritten in Rust: preserves tool calls and Codex collaboration messages, adapts streaming and replay, and owns its native service lifecycle.

## Workspace

The Cargo workspace lives under `rust/` and follows the source product's dependency direction:

| Crate       | Path                    | Depends on                                                         |
| ----------- | ----------------------- | ------------------------------------------------------------------ |
| `runtime`   | `rust/crates/runtime`   | —                                                                  |
| `protocol`  | `rust/crates/protocol`  | —                                                                  |
| `relay`     | `rust/crates/relay`     | `runtime`, `protocol`                                              |
| `serving`   | `rust/crates/serving`   | `runtime`, `relay`                                                 |
| `lifecycle` | `rust/crates/lifecycle` | `runtime`, `serving`                                               |
| `cli`       | `rust/crates/cli`       | `runtime`, `serving`, `lifecycle`; builds `openai-responses-proxy` |

The workspace targets Rust edition 2024 with a floor of `rust-version = "1.100"`; the host's Homebrew Cargo 1.100.1 runs the checks.

## Checks

```sh
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets --locked -- -D warnings
cargo test --manifest-path rust/Cargo.toml --workspace --locked
ethos prove --gate rust-format --json
ethos prove --gate rust-lint --json
ethos prove --gate rust-test --json
```

`mise run check` checks repository formatting through ETHOS; `mise run fix` applies it in a Work Lane. Both need the `ethos` CLI on `PATH`.

## License

MIT — see [LICENSE](LICENSE).
