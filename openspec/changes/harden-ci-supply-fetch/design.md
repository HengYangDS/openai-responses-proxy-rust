# Design

## Context

Before this change, `.config/ci/parameters.toml` declared `[supply] mise_version` and `checks = { github = [] }`. The ETHOS verification model renders the declared commands as a `Check locked supply` step after `Acquire locked product supply` and before `Prepare owned evidence directory` and `Execute installed verification`. The gates declare offline network policy and locked Cargo commands, except `rust-format`, which runs `cargo fmt --check` without `--locked` and needs no network.

## Goals / Non-Goals

**Goals:**

- Fetch every locked Cargo dependency during the declared supply phase on GitHub Actions.
- Keep the workflow generated from the CUE model; edit only repository inputs.

**Non-Goals:**

- Changing gate commands or their offline declaration.
- Adding a cargo-deny or SBOM step, which needs an installed tool declaration this change does not make.

**Survey.** The supply-check hook already exists in the ETHOS CI model; this change only fills the repository parameter. `ethos lane project` regenerates the projection from the installed model.

## Decisions

`supply.checks.github` becomes `["mise exec --locked -- cargo fetch --locked --manifest-path rust/Cargo.toml"]`. `mise exec --locked` keeps the toolchain resolution locked to the same mise configuration as the proof step, and `cargo fetch --locked` refuses a lockfile change while downloading the crates the offline gates need.

The regenerated `.github/workflows/ci.yml` is produced by `ethos lane project` and applied with its previewed patch; it is not edited by hand. The installed model also pins `jdx/mise-action` at v5.7.0 (`c722c743`) where the previous workflow had v5.3.0 (`924e7c58`); the patch carries that pin with the new step.

## Risks / Trade-offs

- Hosted CI downloads crates in a separate step rather than during the first Rust gate; total time is similar.
- Local Proof still relies on the developer machine's Cargo cache; this change affects the hosted workflow only.
