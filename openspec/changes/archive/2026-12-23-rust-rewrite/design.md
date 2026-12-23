# Design

## Context

The Python original in `~/projects/openai-responses-proxy` is a Responses-compatibility proxy
with six product packages (`runtime`, `protocol`, `relay`, `serving`, `lifecycle`, `cli`) and
root modules (`product_identity`, `errors`, `json_value`). Its dependency direction is
`cli -> lifecycle -> serving -> relay -> protocol`, with `runtime` below them. The scaffold
change created the Rust workspace and its quality gates; this change replaces the product's
behavior with Rust implementations ported one unit at a time through `rust-anything`.

## Goals / Non-Goals

**Goals:**

- A pure Rust standalone product that needs no Python source, runtime, or fallback.
- One executable, `openai-responses-proxy`, carrying the lifecycle CLI and the loopback proxy.
- The wire-visible contract and safety boundaries of the original, proved by recorded cases.
- Breaking changes where an essential design serves the product better (ADR-003).

**Non-Goals:**

- Porting `tools/` or `noxfile.py` from the original repository.
- Keeping an installed Python service as an in-place upgrade predecessor.
- Changing the Python reference repository.

## Decisions

- **One binary for both surfaces (ADR-002).** The lifecycle CLI commands and the loopback proxy
  server mode share one executable; the installed native service (launchd on macOS, systemd user
  service on Linux) runs it directly. Alternative: a separate watchdog script or second binary,
  which would add an installable process image without changing behavior.
- **Compatibility boundary (ADR-004).** Kept: request addressing
  `/<scheme>/<authority>/<base path>/responses` and `/models`, default port `8792`,
  `OPENAI_RESPONSES_PROXY_` environment prefix, Responses projection and replay semantics,
  `local_client_required` refusal, bounded recovery classes, HTTP and SSE integrity, and exit
  and status codes. Allowed to change: CLI help and human text, error wording where no recorded
  case shows it is part of a contract, configuration carrier, log text, process structure inside
  the binary, and internal module boundaries. Alternative: byte-for-byte parity with the Python
  output, which would freeze incidental text.
- **Crate boundaries.** The workspace keeps the original package dependency direction:
  `cli -> lifecycle, serving`; `lifecycle -> serving, runtime`; `serving -> relay, runtime`;
  `relay -> protocol, runtime`. `protocol` owns `replay` and `recovery` as nested modules. Ported
  code goes directly into `rust/crates/<unit>`; the workspace is pure Rust from the start (ADR-010).
- **Dependency replacements (ADR-005).** `cyclopts` -> `clap`; `http.server`, `ssl`, and the
  HTTP client stack -> `tokio`, `hyper`, and `rustls` with the platform trust store; `certifi`
  -> the `rustls` platform verifier; `filelock` -> `fs2` or `fd-lock`; `psutil` -> `sysinfo` or
  native platform interfaces; `rich` -> `anstream` and `owo-colors`. Each replacement is
  researched in `rust/research/<topic>.md` before the first unit that uses it is ported.
- **Verification.** `rust/app-cases/` records the CLI surface, the product's public entry point
  (`rust-anything app record` keeps one mode per case directory, CLI or HTTP). The loopback
  server is a private role of the same executable, so its behavior is verified by the `serving`
  and `relay` unit recordings and by Rust integration tests over loopback sockets; `app shadow`
  runs against an isolated original copy started in listener mode. Port each unit in its local
  `rust-anything` harness under the ignored `build/evidence/rust-anything/` through `record`,
  `diff`, and `gate`, and carry the code in `rust/crates/<unit>` (ADR-010). The workspace quality
  gates run on the tracked crates, and the pure Rust binary replays `rust/app-cases/` at 100%
  before the CLI is called done. Waivers, attestations, and bindings remain the owner's
  decisions.
- **Reference copy.** The Python original lives outside this repository. `rust-anything` reads
  an ignored `reference/` copy through `rust/obligations-source.toml`; no Python source is
  tracked here. The unit harnesses are local, ignored evidence regenerated from the tracked
  sources, not part of the product.

## Risks / Trade-offs

- **The original's CLI dispatch (Cyclopts), HTTP routing, and runtime-built environment names
  are not fully enumerated by the obligation detectors** -> commands, flags, routes, and
  environment variables are listed from source in `rust/obligations.md` and attested by the
  owner; recorded cases cover the behavior that is exercised.
- **Platform lifecycle code (launchd, systemd) cannot be exercised identically on one host** ->
  each target is built or checked where it is installed; the non-native platform is verified at
  its checkpoint.
- **Human-facing text and configuration format may change (ADR-003)** -> recorded cases compare
  status and exit codes; intentional breaks are listed in `rust/DECISIONS.md` and reported at
  each checkpoint.
- **An ignored `reference/` copy is local to a checkout** -> it is recreated from
  `~/projects/openai-responses-proxy` when missing and is removed before the lane retires.
