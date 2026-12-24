# Design

## Context

`cli.rs` builds an installed payload fixture with `installed_fixture`, which writes a canonical `runtime-config.json` through `write_canonical_config` with default values. The listener projects that file into its environment and configures the relay from it. `relay::settings::request_body_max_bytes` now reads the loaded `runtime::config::Settings`, and `relay::responses::read_responses_body` rejects a body whose `Content-Length` exceeds it with status 413 and code `request_body_rejected`.

## Goals / Non-Goals

**Goals:**

- One integration test that fails if the listener ignores a configured limit.

**Non-Goals:**

- Testing every configured value end to end; the body limit proves the path once.

## Decisions

- Write the fixture with the existing helper and then replace `request_body_max_bytes` in `runtime-config.json` with 4096, the accepted minimum, before starting the listener. Reuse `mock_upstream` to prove the refused request never reaches the upstream.

## Risks / Trade-offs

The test depends on the listener reading the installed configuration; that is the behavior under test.
