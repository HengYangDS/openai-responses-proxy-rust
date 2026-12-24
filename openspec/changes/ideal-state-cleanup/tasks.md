# Tasks

- [x] 1.1 Delete the rust-anything files under `rust/` and remove the workspace metadata, ETHOS identifier source, ignore-rule comment, and decision-index reference.
- [x] 1.2 Add DR-0002 and DR-0003 to `docs/decisions/`, update the decisions index, `dr-0001`, `docs/guides/install.md`, and `CHANGELOG.md` references.
- [x] 2.1 Replace relay settings constants and path logic with `runtime::config::Settings` loaded at configuration, and update relay callers.
- [x] 2.2 Merge `posix_join` into `runtime::config` and point `lifecycle::runtime_spec` at it; reuse `replay::pyval` from `protocol::pyval`.
- [x] 3.1 Remove Python port provenance comments from Rust sources and correct the stale product name in `openspec/specs/`.
- [x] 3.2 Update `CHANGELOG.md`, run format and the full Proof gates.
