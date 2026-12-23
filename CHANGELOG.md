# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [8.0.11] - 2026-12-23

### Added

- First standalone pure Rust release of `openai-responses-proxy`. One native binary carries the lifecycle CLI and the loopback proxy server, keeps the Responses wire contract and Codex collaboration and tool-call behavior, and needs no Python runtime or fallback.

### Changed

- Declare the `main` and `dev` branches and `v*` tags as protected refs, and keep the accepted head mirrored to the release branch in this strong-paradigm repository.
