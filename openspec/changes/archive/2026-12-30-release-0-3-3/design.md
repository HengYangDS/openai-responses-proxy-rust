# Design

## Context

The repository releases carry the accepted `dev`/`main` head as a signed tag, signed platform packages, a GitHub release and a Homebrew formula. `v0.3.2` shipped the six relay recovery and streaming fixes; the protocol stale-dependency fix (`23469e4`) and the `XDG_BIN_HOME` deletion (`0e31be4`) are accepted on `dev` and `main` but unreleased.

## Goals / Non-Goals

**Goals:**

- Publish `0.3.3` with the two accepted changes.
- Keep the release procedure identical to `0.3.2`: version files, changelog, distribution page, Proof, signed tag, signed packages, GitHub release, Homebrew formula and host service upgrade.

**Non-Goals:**

- No feature change, dependency update or decision-record change.
- No change to the release asset names beyond the version.

**Survey.** No new module or capability is created; the change edits version, changelog and distribution files. No tool survey is needed.

## Decisions

**Version and changelog.** `VERSION`, `rust/Cargo.toml` `[workspace.package] version`, and the six `openai-responses-proxy-rust-*` package entries in `rust/Cargo.lock` move to `0.3.3`; the 0.3.3 section records the stale-dependency panic fix under Fixed and the unreachable command-path deletion under Changed.

**Distribution.** The distribution page names `v0.3.3` and its two archive names; content otherwise unchanged.

## Risks / Trade-offs

- The GitHub release asset upload failed with HTTP 408 on 0.3.1 and 0.3.2; the release step creates the release without assets first and uploads each asset with retries.
- The host service upgrade keeps the 0.3.2 generation as its rollback predecessor.
