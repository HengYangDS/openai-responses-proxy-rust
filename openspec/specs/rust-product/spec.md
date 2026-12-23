# rust-product Specification

## Purpose

The Rust product replaces the Python `openai-responses-proxy` as a standalone executable that
keeps the wire-visible Responses proxy contract and safety boundaries, and the port proves each
unit against recorded behavior of the original.

## Requirements

### Requirement: Wire-visible request contract

The proxy SHALL serve `/<scheme>/<authority>/<base path>/responses` and
`/<scheme>/<authority>/<base path>/models` on a loopback listener whose default port is `8792`,
and SHALL read product-scoped settings from `OPENAI_RESPONSES_PROXY_` environment variables.

#### Scenario: Responses request enters the proxy

- **WHEN** a local client sends a Responses request to the loopback listener on a path that names
  the upstream origin
- **THEN** the proxy forwards it to that upstream origin after projection and admission, and
  returns the upstream response

#### Scenario: Non-local data request is refused

- **WHEN** a data request carries `Origin`, `Sec-Fetch-*`, or a non-loopback `Host`
- **THEN** the proxy refuses it with the JSON error `local_client_required` and performs no
  upstream I/O

### Requirement: Single binary

The repository SHALL build one executable, `openai-responses-proxy`, that provides the lifecycle
CLI commands `install`, `status`, `doctor`, `recover`, `reload`, `rollback`, and `uninstall`,
and the loopback proxy server mode.

#### Scenario: Lifecycle command is available

- **WHEN** `openai-responses-proxy --help` runs
- **THEN** it exits with status 0 and names the seven lifecycle commands

### Requirement: Recorded-behavior proof

Every ported unit SHALL pass its `rust-anything` gate against recorded cases of the original, and
the pure Rust binary SHALL replay the recorded app cases at 100% before the product is complete.

#### Scenario: Pure Rust binary replays recorded cases

- **WHEN** `rust-anything app replay` runs against the Rust binary
- **THEN** it reports 100% passed with no fallback path
