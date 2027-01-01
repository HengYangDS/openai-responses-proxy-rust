# Design

## Context

`release-package` in `.config/mise/config.toml` builds each platform archive from `bin/openai-responses-proxy-rust` and `LICENSE`, and writes the manifest `files` map with their SHA-256 digests. `lifecycle::artifact::archive_files` admits only `LICENSE` or runtime inventory files in `files`, skips `LICENSE` from the serving blobs, and requires every other entry to match an archive member digest and mode.

## Goals / Non-Goals

**Goals:**

- Put the license identifier and text of each third-party crate in the locked dependency graph in each platform archive as `THIRD_PARTY_NOTICES`, with its digest recorded in the platform manifest.

**Non-Goals:**

- A separate top-level release asset or a notices file for build-only tooling such as cargo-deny and Syft.
- Changing the SBOM, the checksum list, the signature, or what `install` serves at runtime.

**Survey.** `tool-survey "generate third party license notices for cargo release with cargo-about"` found no installed skill or CLI for license notice generation. The mise registry has no `cargo-about` entry, but the `github:EmbarkStudios/cargo-about` backend resolves versions and `cargo-about 0.9.3` installs a prebuilt binary for macOS arm64 and Linux x86-64 (`aarch64-apple-darwin`, `x86_64-unknown-linux-musl`), matching both release platforms. It reads crate license files from the local cargo cache and needs no network after `cargo fetch --locked`.

## Decisions

`"github:EmbarkStudios/cargo-about" = "0.9.3"` is pinned in `.config/mise/config.toml` and locked for both platforms. `rust/about.toml` accepts the same ten license identifiers as `rust/deny.toml` and ignores the first-party workspace crates through `private = { ignore = true }`; `rust/about.hbs` groups licenses with their texts and lists the crates that use each one. The `release-package` task runs `cargo fetch --locked`, then generates the notices once into a temporary file with `cargo-about generate --manifest-path "$ROOT/rust/Cargo.toml" --locked --offline --fail -o "$NOTICES" "$ROOT/rust/about.hbs"`, copies the result into each archive root as `THIRD_PARTY_NOTICES` (mode `0644`), and adds its digest to the manifest `files` map.

`lifecycle::artifact` extends the `LICENSE` metadata treatment to `THIRD_PARTY_NOTICES`: both are admitted in `files`, must be present in the archive with mode `0644` and their manifest digest, and are excluded from serving blobs. Every manifest-listed file must be present in the archive.

## Risks / Trade-offs

- Generated notices grow with the bundled dependency graph (about 225 KB of text on this lockfile); the archive grows by the combined license texts.
- The output depends on crate sources in the cargo cache; generation follows `cargo fetch --locked` and uses `--fail`, which fails the release when a license expression cannot be read, synthesized, or clarified or an identifier is outside `accepted`. With `--offline`, a crate that declares a license but ships no license file still falls back to the generic license text without its copyright line; that remains a residual risk.
- `cargo-about` is installed through the mise GitHub backend rather than the aqua registry used by the other tools; the resolved version and asset URLs are recorded in `.config/mise/mise.lock`.
