# Design

## Context

`upstream_handlers::USER_AGENT` is the constant `"Python-urllib/3.14"`, used by the upstream client when the request has no `User-Agent` header. `serving::handoff::protocol::process::native_process_environment` and `lifecycle::candidate::native_environment` filter inherited environment variables whose names start with `PYTHON`, `PYINSTALLER_`, or `_PYI_`, and the serving copy adds `PYINSTALLER_RESET_ENVIRONMENT=1`.

## Goals / Non-Goals

**Goals:**

- The product identifies itself by its own slug and version upstream.
- Native child environments are built only from the product's own state rules.

**Non-Goals:**

- Changing how request headers from the client are forwarded.
- Changing product-prefix environment isolation.

## Decisions

- `USER_AGENT` becomes a function returning `format!("{}/{}", identity::PRODUCT_SLUG, identity::VERSION)`, so the value follows the product identity constants.
- The `is_runtime_state` helpers keep only the product-prefix test; the `PYINSTALLER_RESET_ENVIRONMENT` push is deleted.

## Risks / Trade-offs

An upstream that keyed on the earlier `User-Agent` sees a new value; the product name and version are the honest identity, and a client-supplied `User-Agent` still passes through unchanged.
