# openai-responses-proxy-rust

A single-binary, pure Rust local compatibility proxy for third-party OpenAI Responses APIs. It preserves tool calls and Codex collaboration messages, adapts streaming and replay, and exposes a loopback-only listener with a native lifecycle CLI.

## Product

`openai-responses-proxy-rust` is a standalone Rust product with no external runtime dependency. One executable carries both the public command grammar and the loopback proxy server; the listener is local-client-only, defaults to `127.0.0.1:8792`, and keeps product-scoped settings under the `OPENAI_RESPONSES_PROXY_RUST_` environment prefix.

## Install

On macOS arm64 or Linux x86-64, Homebrew installs the command and its signed release kit:

```sh
brew install HengYangDS/tap/openai-responses-proxy-rust
```

The formula does not register the service; run the `install` command it prints to verify and activate the staged kit. You can also download the release archive (with `LICENSE` and `THIRD_PARTY_NOTICES`) and its platform manifest, the release CycloneDX SBOM, checksums, signature, and trust anchor from the [GitHub Releases](https://github.com/HengYangDS/openai-responses-proxy-rust/releases) page. Follow [docs/guides/install.md](docs/guides/install.md) for checksum and signature verification, extraction, PATH setup, and the current native-installer boundary.

Then point a client base URL at its upstream through the listener: `http://127.0.0.1:8792/<scheme>/<authority>/<base path>`. See [docs/guides/client-route.md](docs/guides/client-route.md).

## Documentation

Start at [docs/README.md](docs/README.md). Architecture, decisions, governance, guides, and reference material live under `docs/`.

## Workspace

The Cargo workspace lives under `rust/` with one dependency direction:

| Crate       | Path                    | Depends on                                                              |
| ----------- | ----------------------- | ----------------------------------------------------------------------- |
| `runtime`   | `rust/crates/runtime`   | —                                                                       |
| `protocol`  | `rust/crates/protocol`  | `runtime`                                                               |
| `relay`     | `rust/crates/relay`     | `runtime`, `protocol`                                                   |
| `serving`   | `rust/crates/serving`   | `runtime`, `protocol`, `relay`                                          |
| `lifecycle` | `rust/crates/lifecycle` | `runtime`, `protocol`, `serving`                                        |
| `cli`       | `rust/crates/cli`       | `runtime`, `serving`, `lifecycle`; builds `openai-responses-proxy-rust` |

The workspace targets Rust edition 2024 with a floor of `rust-version = "1.100"`; the mise tool supply pins Rust 1.100.1 in `.config/mise/config.toml` and `.config/mise/mise.lock`.

## Checks

```sh
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets --locked -- -D warnings
cargo test --manifest-path rust/Cargo.toml --workspace --locked
cargo doc --manifest-path rust/Cargo.toml --workspace --no-deps --locked --offline --config 'build.rustdocflags=["-D", "warnings"]'
ethos prove --gate rust-format --json
ethos prove --gate rust-lint --json
ethos prove --gate rust-test --json
ethos prove --gate rust-layout --json
ethos prove --gate rust-doc --json
```

`mise run check` checks repository formatting through ETHOS; `mise run fix` applies it in a Work Lane. Both need the `ethos` CLI on `PATH`.

## License

MIT — see [LICENSE](LICENSE).
