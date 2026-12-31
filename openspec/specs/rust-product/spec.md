# rust-product Specification

## Purpose

The product is a standalone executable that keeps the wire-visible Responses proxy contract
and safety boundaries, and its test suite proves that contract.

## Requirements

### Requirement: Wire-visible request contract

The proxy SHALL serve `/<scheme>/<authority>/<base path>/responses` and
`/<scheme>/<authority>/<base path>/models` on a loopback listener whose default port is `8792`,
and SHALL read product-scoped settings from `OPENAI_RESPONSES_PROXY_` environment variables.
Admission SHALL match HTTP header names case-insensitively, while header values keep their
literal meaning.

#### Scenario: Responses request enters the proxy

- **WHEN** a local client sends a Responses request to the loopback listener on a path that names
  the upstream origin
- **THEN** the proxy forwards it to that upstream origin after projection and admission, and
  returns the upstream response

#### Scenario: Non-local data request is refused

- **WHEN** a data request carries `Origin`, `Sec-Fetch-*`, or a non-loopback `Host`, in any
  letter case of the header name
- **THEN** the proxy refuses it with the JSON error `local_client_required` and performs no
  upstream I/O

#### Scenario: Header names are matched case-insensitively

- **WHEN** a loopback client sends a request with a `Host` header in lowercase, mixed case or
  uppercase naming a loopback host, and no `Origin` or `Sec-Fetch-*` header in any letter case
- **THEN** the proxy admits the request to the upstream origin

### Requirement: Single binary

The repository SHALL build one executable, `openai-responses-proxy-rust`, that provides the lifecycle
CLI commands `install`, `status`, `doctor`, `recover`, `reload`, `rollback`, and `uninstall`,
and the loopback proxy server mode.

#### Scenario: Lifecycle command is available

- **WHEN** `openai-responses-proxy-rust --help` runs
- **THEN** it exits with status 0 and names the seven lifecycle commands

### Requirement: Workspace quality gates

The workspace SHALL pass formatting, lint, the full test suite, and the architecture layout gate
before any change lands.

#### Scenario: Tests pass standalone

- **WHEN** `cargo test --manifest-path rust/Cargo.toml --workspace --locked` runs
- **THEN** every test passes with no external runtime or fallback path
