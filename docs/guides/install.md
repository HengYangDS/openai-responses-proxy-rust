---
subject: openai-responses-proxy-rust:install
role: how-to
state: canonical
relations:
  part_of: README.md
---

# Install and Verify

The canonical installation path is the signed release asset:

```sh
openai-responses-proxy-rust install \
  --asset openai-responses-proxy-rust-X.Y.Z-<platform>.tar.gz \
  --trust-anchor allowed-signers
```

Each archive contains `bin/openai-responses-proxy-rust`, `LICENSE`, and `THIRD_PARTY_NOTICES`
with the license texts of the locked third-party dependencies.

Keep the archive beside its platform manifest, the release SBOM
`openai-responses-proxy-rust-X.Y.Z-sbom.cdx.json`, `SHA256SUMS`, `SHA256SUMS.sig`, and the
`allowed-signers` trust anchor. Supported platforms are `macos-arm64` and `linux-x86_64`; the
command refuses any other host or archive platform.

## Homebrew

On `macos-arm64` and `linux-x86_64`, the tap `HengYangDS/homebrew-tap` delivers the same signed
release:

```sh
brew install HengYangDS/tap/openai-responses-proxy-rust
```

The formula installs the `openai-responses-proxy-rust` command and stages the signed release kit
(the archive, platform manifest, `SHA256SUMS`, `SHA256SUMS.sig`, and `allowed-signers`) under the
formula's `libexec/release/`. Homebrew does not register the service.

After installing, run the `install` command that Homebrew prints (also shown by
`brew info openai-responses-proxy-rust`) pointing at that staged kit. Pass `--port PORT` on a
first install to choose a port other than 8792.

After `brew upgrade`, run the printed `install` command again with the new kit. Homebrew refuses
an Intel Mac and an ARM64 Linux host because no release archive exists for either.

`brew uninstall openai-responses-proxy-rust` removes the Homebrew command and the staged release
kit, but leaves a service that the product's `install` command started in place. Run
`openai-responses-proxy-rust uninstall` first to remove the service and its command link; add
`--purge` to remove the payload generations and state as well.

## What the command verifies

- `SHA256SUMS` carries one authorized principal in the
  `openai-responses-proxy-rust-release` namespace, and the signature verifies against the trust
  anchor.
- The signed checksums match the archive and the platform manifest bytes.
- The platform manifest agrees on product, version, platform, archive name, and archive digest.
- Every archive member is a declared regular file under the single release root. The executable
  is `bin/openai-responses-proxy-rust` with mode `0755`; other payload files are mode `0644`;
  every digest matches the manifest. Links and other member types are refused.

Admission completes before the command writes anything under the installation root.

## What it installs

- One immutable payload generation under
  `~/Library/Application Support/openai-responses-proxy-rust/generations/` on macOS, or the
  equivalent XDG data path on Linux, with its manifest, release receipt, and runtime
  configuration.
- A native user service that runs the product watchdog:
  - macOS: `~/Library/LaunchAgents/openai-responses-proxy-rust.watchdog*.plist`, loaded in the
    user's GUI or Background session, keeping the watchdog alive with a five-second throttle.
  - Linux: `~/.config/systemd/user/openai-responses-proxy-rust.watchdog*.service`, `Restart=always`,
    and `KillMode=control-group` so stopping the unit also stops the listener.
- A command symlink in `~/.local/bin/openai-responses-proxy-rust` and an installed release record.

The command records success only after `/healthz` reports the installed release, serving payload,
receipt, and manifest identities, `accepting: true`, not draining, from a listener process that
belongs to the installed generation. A failed installation removes the candidate payload and
service and restores the prior selector and command.

Logs live beside the installation state under the product state directory (`watchdog.log` and
`watchdog.stderr.log` on macOS; the same names under the XDG state path on Linux).

## Upgrade, rollback, and reload

- `install --asset ...` with a newer release upgrades in place. The installed listener port is
  preserved; pass `--port` only when a first installation should use a non-default port. An
  upgrade stops the running service, activates the new generation, starts the supervisor again,
  and proves the new identity. The interruption is bounded by the command's
  `--timeout-seconds`.
- `status` reports `running`, `stopped`, `degraded`, `invalid`, or `not_installed`, with service
  state, listener pids, payload integrity, retained rollback pair, and runtime identity.
- `rollback --to-release X.Y.Z` returns to the verified retained predecessor through the same
  transaction and health proof. It reports `unchanged` when the requested release is already
  installed and `unavailable` when no predecessor is retained.
- `reload` restarts the supervised runtime and reports `reloaded` when the listener pid changes,
  `started` otherwise, with the new listener pid.
- `recover` resolves an interrupted transaction from its journal. `materialized`, `activated`, and
  `recovery_required` states roll back to the prior projection; `finalized` completes retention and
  pruning; `closed`, `rolled_back`, and `purged` resume exact disposal.

## Uninstall

```sh
openai-responses-proxy-rust uninstall          # remove service, runtime, and command link
openai-responses-proxy-rust uninstall --purge  # also remove owned payload generations and state
```

Without `--purge` the payload generations, selector, and installed record remain, so the same
release can be installed again without downloading it. `--purge` removes only files named by the
verified inventory and is repeatable after an interruption.

## Manual verification

The same assets can be verified without installing; download every asset of the release into one
directory (both platform archives and manifests, `openai-responses-proxy-rust-X.Y.Z-sbom.cdx.json`,
`SHA256SUMS`, `SHA256SUMS.sig`, and `allowed-signers`), then run:

```sh
ssh-keygen -Y verify -f allowed-signers -I openai-responses-proxy-rust-release \
  -n openai-responses-proxy-rust-release -s SHA256SUMS.sig < SHA256SUMS
shasum -a 256 -c SHA256SUMS
tar -xzf openai-responses-proxy-rust-X.Y.Z-<platform>.tar.gz
./openai-responses-proxy-rust-X.Y.Z-<platform>/bin/openai-responses-proxy-rust --version
```

## Boundary

Windows is not supported. Upgrade and rollback use bounded stop/start supervision rather than a
zero-downtime listener handoff; the decision is recorded in DR-0002, and the serving-domain
handoff protocol was removed in DR-0004.
