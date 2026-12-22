# Obligations

The inventory that `rust-anything obligations . --json` and
`rust-anything obligations . --evidence --json` report for this repository and the decisions that
close its blockers. This file records the state after task 9.3 on 2026-12-22.

## Source

`rust/obligations-source.toml` names the Python original under the ignored `reference/` copy:
`cli/__main__.py` (the executable module boundary), plus `cli/application.py`,
`serving/server.py`, and `runtime/config.py`, because the detectors do not follow imports and
those modules declare the CLI surface, HTTP routes, environment reads, and error paths. The file
declares the 7 public commands and 27 flags read from `cli/application.py` and `cli/options.py`.

## Inventory

| Family     | Completeness | Listed                    | Resolution                                                                       |
| ---------- | ------------ | ------------------------- | -------------------------------------------------------------------------------- |
| export     | complete     | 0                         | no exported Python API in scope                                                  |
| command    | partial      | 7                         | 4 matched by cases; 3 bound in `rust/obligations-bindings.toml`; family attested |
| flag       | partial      | 27                        | 23 bound in `rust/obligations-bindings.toml`; 4 waived; family attested          |
| route      | unknown      | 0                         | 4 sites not enumerated; family attested                                          |
| env        | partial      | 2 (`HOME`, `USERPROFILE`) | `HOME` matched; `USERPROFILE` waived; family attested                            |
| error-path | partial      | 18                        | 1 module entry bound; 17 waived; family attested                                 |

Recorded sources: 34 CLI cases, 0 HTTP cases, 0 bridged units.

## Decisions

- Bindings: 27 `[[bind]]` entries in `rust/obligations-bindings.toml` close the three command
  obligations, 23 flag obligations, and the module `SystemExit(main())` error path through the
  recorded CLI cases that exercise each one.
- Waivers: 22 obligations are waived in `rust/obligations-decisions.toml` under ADR-017 through
  ADR-023, each with the reason recorded there and in `rust/DECISIONS.md`.
- Attestations: the `command`, `flag`, `route`, `env`, and `error-path` families are attested in
  `rust/obligations-decisions.toml` under ADR-024 through ADR-028.

`rust-anything obligations . --check` exits 0 with empty `blocking.uncovered`,
`blocking.families`, `blocking.wildcards`, and `blocking.fallbacks`.
