# Proposal

## Why

The tap `HengYangDS/homebrew-tap` now publishes a formula for this product (`openai-responses-proxy-rust` 0.2.0), but the README, install guide, and distribution page still name only the GitHub release archive. A user who installs through Homebrew has to know what the formula stages, that it does not register the service, and how to run the product's own `install` command afterwards.

## What Changes

- Name the Homebrew channel in the README install section.
- Add a Homebrew section to the install guide covering the install command, the staged release kit, the follow-up `install` invocation (including `--port` on a first install), the rerun after `brew upgrade`, and removal.
- Record the tap in the distribution page as a delivery channel that ships the signed release artifacts without rebuilding or re-signing them.
- Declare the host executables the installation guide names (`brew`, `openai-responses-proxy-rust`, `shasum`, `tar`) in `system/surfaces.toml` so the product reference closure admits them.

Out of scope: changing the CLI, release assets, or the tap formula itself.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change.

### Modified Capabilities

None.

## Impact

- `README.md`, `docs/guides/install.md`, `docs/architecture/distribution.md`, `system/surfaces.toml`.
