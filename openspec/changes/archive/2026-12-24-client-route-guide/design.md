# Design

## Context

`relay::addressing::resolve` accepts `/<scheme>/<authority>/<base path>/(responses|models)`, rejects `http` upstreams whose host is not loopback, and preserves the query string. The listener defaults to `127.0.0.1:8792` and takes `OPENAI_RESPONSES_PROXY_RUST_PROXY_PORT`. `replay::projection` forces `store=false` and removes provider binding fields before forwarding. None of this is written down for a user.

## Goals / Non-Goals

**Goals:**

- One how-to page that takes a user from an installed release to a working client base URL.
- Every claim in the page traceable to the routing, configuration, or projection code at this change's head.

**Non-Goals:**

- Documenting per-client configuration grammars; the page names the base-URL rule and leaves client-specific setup to each client.
- Covering handoff control endpoints, which belong to the lifecycle controller, not clients.

## Decisions

The page lives under `docs/guides/` as a how-to with front matter `part_of: README.md`, is listed in the guides index and the documentation table, and joins the `REQUIRED_DOCS` closed set in the layout gate so the gate proves it exists.

## Risks / Trade-offs

Copying behavior claims from the reference product's README risks drift; the page states only what the Rust code implements at this head, and the layout gate keeps the page in the required set so future edits stay visible.
