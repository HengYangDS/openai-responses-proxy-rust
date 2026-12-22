# Obligations

The inventory that `rust-anything obligations . --json` and
`rust-anything obligations . --evidence --json` report for this repository, and the recorded
cases that exercise each obligation. Re-run both commands after recording or bridging a unit;
this file records the state at task 2.2 and the decisions that remain with the owner.

## Source

`rust/obligations-source.toml` names the Python original under the ignored `reference/` copy:
`cli/__main__.py` (the executable module boundary), plus `cli/application.py`,
`serving/server.py`, and `runtime/config.py`, because the detectors do not follow imports and
those modules declare the CLI surface, HTTP routes, environment reads, and error paths. The file
declares the 7 public commands and 27 flags read from `cli/application.py` and `cli/options.py`.

## Inventory

| Family     | Completeness | Listed                    | Matched by cases                                 | Note                                                                                                       |
| ---------- | ------------ | ------------------------- | ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| export     | complete     | 0                         | 0                                                | no exported Python API in scope                                                                            |
| command    | partial      | 7                         | 4 (`recover`, `rollback`, `status`, `uninstall`) | 10 sites not enumerated (Cyclopts dispatch); `doctor`, `install`, `reload` uncovered                       |
| flag       | partial      | 27                        | 0                                                | declarations from source; detector has no Cyclopts parser, so each needs a bound case                      |
| route      | unknown      | 0                         | 0                                                | 4 sites not enumerated (`http.server` routing); needs owner attestation                                    |
| env        | partial      | 2 (`HOME`, `USERPROFILE`) | 1 (`HOME`)                                       | 8 sites not enumerated (prefixed names built at runtime); `USERPROFILE` uncovered                          |
| error-path | partial      | 17                        | 0                                                | 1 module-level `SystemExit`, 9 in `cli/application.py`, 6 in `runtime/config.py`, 1 in `serving/server.py` |

Recorded sources: 34 CLI cases, 0 HTTP cases, 0 bridged units.

## Uncovered obligations and the recorded cases that exercise them

- `doctor`, `install`, `reload`: the recorded cases exist (`cli:doctor-help`,
  `cli:doctor-json-not-installed`, `cli:doctor-not-installed`, `cli:install-help`,
  `cli:install-missing-asset`, `cli:install-json-missing-asset`, `cli:install-json-timeout`,
  `cli:reload-help`, `cli:reload-json-not-installed`, `cli:reload-json-timeout`) but the evidence
  reader skips `--help` spellings and non-zero exits, so the tool asks for a bound case.
- 27 flags: no case is read for a flag declaration; each flag needs a bound case.
- `env:USERPROFILE`: no recorded CLI case sets `USERPROFILE`.
- 17 error paths: each names its candidate in `--evidence`; `runtime/config.py` and
  `serving/server.py` paths will also be reached by unit recordings with `--inputs` when those
  units are bridged.
- `route`: the detector cannot enumerate `http.server` routes. The product's routes, read from
  `serving/server.py`, are `GET /healthz`, `POST /control/handoff`, and the relayed
  `/models` and `/<scheme>/<authority>/<base path>/responses` paths for `GET`, `POST`, `PUT`,
  `PATCH`, and `DELETE`; they need owner attestation.

## Owner decisions (not taken)

`rust-anything` treats bindings, attestations, and waivers as the owner's decisions.
`obligations --check` lists the uncovered items above until the owner decides, at task 9.3 or
earlier:

- bind recorded cases to the uncovered commands, flags, and error paths
  (`rust/obligations-bindings.toml`), or waive them;
- attest the route family and the environment family's remainder
  (`rust/obligations-decisions.toml`).
