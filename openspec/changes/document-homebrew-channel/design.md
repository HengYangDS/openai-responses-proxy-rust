# Design

## Context

The product's distribution contract is defined in `docs/architecture/distribution.md`: each release publishes two platform archives with a platform manifest, `SHA256SUMS`, `SHA256SUMS.sig`, and `allowed-signers`. The product's own `install` command verifies that signed set and owns the generation, service unit, and command link.

The tap `HengYangDS/homebrew-tap` now carries `Formula/openai-responses-proxy-rust.rb` for `v0.2.0`. The formula installs the CLI and the signed release kit under `libexec/release/`, and its caveats print the `install` command; Homebrew does not register the service.

## Goals / Non-Goals

**Goals:**

- Let a reader find the Homebrew channel from the README, install guide, and distribution page.
- State clearly that Homebrew delivers the files but the product's `install` command activates the service.

**Non-Goals:**

- Changing the formula or the release process.
- Adding a Homebrew `service` block or any second service lifecycle owner.

## Decisions

- Declare the runtime executables in `system/surfaces.toml`. The ETHOS product reference closure admits only executables named by a repository declaration. The installation guide names `brew`, `openai-responses-proxy-rust`, `shasum`, and `tar`, which the product surface does not otherwise declare, so the repository lists them as its runtime executables, as sibling repositories declare their own host tools; `ssh-keygen` is already declared by the product surface.
- Keep Homebrew as a delivery channel only. A Homebrew install hook runs sandboxed and cannot write the user data directory or load a launchd/systemd unit, and a separate Homebrew service would compete with the product's watchdog supervisor. The formula therefore stages the release kit and leaves activation to the product's `install` command.
- Keep the canonical path in the install guide unchanged: the signed release asset with `install --asset ... --trust-anchor ...`. The Homebrew section points at the same command with the staged paths.

## Risks / Trade-offs

- A `brew upgrade` replaces the staged kit but does not upgrade the running service; the guide states that the `install` command must be run again after an upgrade.
- The tap formula is maintained outside this repository, so the README links to it rather than duplicating its version or checksums.
