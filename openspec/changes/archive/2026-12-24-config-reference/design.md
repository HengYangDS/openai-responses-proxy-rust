# Design

## Context

`runtime::config::load` reads the product-prefixed environment variables, validates each default and range, and derives path roots from `HOME`, `XDG_DATA_HOME`, and `XDG_STATE_HOME`. `lifecycle::runtime_spec` writes the resolved values into the payload's `runtime-config.json`, and the watchdog projects them back into the listener environment. The values differ between a first install, an upgrade, and a manual run, so the page states each surface by its owner instead of one simplified rule.

## Goals / Non-Goals

**Goals:**

- One table of variables with defaults and ranges matching `runtime::config::load` at this head.
- A short statement of where installation stores the resolved configuration and which commands read it.

**Non-Goals:**

- Redefining precedence rules; the page describes what the code does and points to the CLI reference for command options.
- Release packaging variables, which belong to the repository's mise task and not the installed product.

## Decisions

The page is a reference under `docs/reference/`, listed in the reference index and documentation table, and added to `REQUIRED_DOCS` so the layout gate proves it exists.

## Risks / Trade-offs

Defaults and ranges drift if code changes without the page; the layout gate keeps the page in the closed set, and every number is stated once in a table so a future update is a single diff.
