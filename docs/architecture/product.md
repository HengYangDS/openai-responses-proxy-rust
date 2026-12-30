---
subject: openai-responses-proxy-rust:architecture-product
role: explanation
state: canonical
relations:
  part_of: README.md
---

# Product and Workspace

`openai-responses-proxy-rust` is one native executable carrying two surfaces: the public lifecycle CLI (`install`, `status`, `doctor`, `recover`, `reload`, `rollback`, `uninstall`) and the loopback HTTP proxy. The proxy addresses upstream Responses services through `/<scheme>/<authority>/<base path>/responses` and `/models`; it keeps no registry, holds no credentials, and refuses non-local clients with `local_client_required`.

The Cargo workspace lives under `rust/`. Its dependency direction is closed: `runtime` is the base crate, `protocol` depends on `runtime`, `relay` depends on `runtime` and `protocol`, `serving` on `runtime`, `protocol` and `relay`, `lifecycle` on `runtime`, `protocol` and `serving`, and `cli` composes `runtime`, `serving`, and `lifecycle` into the executable. The architecture test and `rust-layout` Proof gate enforce this set and the root/documentation layout.

The runtime keeps Responses projection, stateless replay, bounded recovery, SSE integrity, and loopback-only admission. The product-scoped environment prefix is `OPENAI_RESPONSES_PROXY_RUST_`; the executable name and service identifiers derive from the `openai-responses-proxy-rust` product slug.
