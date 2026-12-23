---
subject: openai-responses-proxy-rust:install
role: how-to
state: canonical
relations:
  part_of: README.md
---

# Install and Verify

The `v0.1.0` release provides `macos-arm64` and `linux-x86_64` binary packages. The verified installation path is a manual download, checksum and signature verification, archive extraction, and adding the binary to `PATH`. The native service installer command is still a bounded implementation boundary and is not required for this verification.

## Download

Download all assets for the platform from the release page:

- `openai-responses-proxy-rust-0.1.0-<platform>.tar.gz`
- `openai-responses-proxy-rust-<platform>.manifest.json`
- `SHA256SUMS`, `SHA256SUMS.sig`, `allowed-signers`

Replace `<platform>` with `macos-arm64` or `linux-x86_64`.

## Verify

Keep `SHA256SUMS`, `SHA256SUMS.sig`, and `allowed-signers` in the same directory as the downloaded archive and manifest, then verify the signature and the checksums:

```sh
ssh-keygen -Y verify -f allowed-signers -I openai-responses-proxy-rust-release \
  -n openai-responses-proxy-rust-release -s SHA256SUMS.sig < SHA256SUMS
shasum -a 256 -c SHA256SUMS
```

The manifest must name the same archive, platform, version, and file digests as the archive itself.

## Extract and run

```sh
tar -xzf openai-responses-proxy-rust-0.1.0-<platform>.tar.gz
./openai-responses-proxy-rust-0.1.0-<platform>/bin/openai-responses-proxy-rust --version
./openai-responses-proxy-rust-0.1.0-<platform>/bin/openai-responses-proxy-rust --help
```

The version must be `0.1.0`. To put the binary on `PATH`, move or copy it to a directory such as `~/.local/bin`:

```sh
install -m 0755 openai-responses-proxy-rust-0.1.0-<platform>/bin/openai-responses-proxy-rust ~/.local/bin/openai-responses-proxy-rust
```

## Boundary

The current release verifies artifact integrity and the extracted binary. The command `openai-responses-proxy-rust install --asset ... --trust-anchor ...` validates its input paths but does not yet perform the native launchd/systemd installation transaction; do not expect that command to install a service in `0.1.0`.
