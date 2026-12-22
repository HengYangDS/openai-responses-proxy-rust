# Research: replacing Cyclopts with a Rust CLI parser

Status: research complete (2026-12-20). Scope: the `cyclopts==5.8.1` dependency in
`reference/openai-responses-proxy/src/openai_responses_proxy/cli/` and the candidate
`clap` named in ADR-005 (`rust/DECISIONS.md`).

Primary sources read for this note:

- Original code: `cli/application.py`, `cli/options.py`, `cli/outcome.py`,
  `cli/presentation.py`, `cli/__main__.py`, `product_identity.py`, `errors.py`,
  `runtime/config.py`, `lifecycle/context.py`, `serving/roles.py`; recorded CLI cases in
  `rust/app-cases/` and `rust/app-cases-inputs.jsonl`.
- Cyclopts `v5.8.1` source on GitHub (`parameter.py`, `bind.py`, `core.py`, `exceptions.py`,
  `utils.py`, `validators/_number.py`, `_convert.py`, `argument/_argument.py`) and the
  recorded original outputs.
- crates.io API for versions on 2026-12-20; docs.rs and the `v4.6.10` source tag of
  `clap-rs/clap` (`clap_builder/src/error/mod.rs`, `error/format.rs`, `error/context.rs`,
  `parser/parser.rs`, `output/help_template.rs`, `clap_lex/src/lib.rs`,
  `util/str_to_bool.rs`).

## Decision

**Chosen crate: `clap` 4.6.10**, the latest stable release on 2026-12-20 (published
2026-11-24; MSRV 1.85, below the workspace's Rust 1.100). The matching derive crate is
`clap_derive` 4.6.9. This confirms ADR-005.

Recommended dependency shape:

```toml
clap = { version = "=4.6.10", features = ["wrap_help"] }
```

- Default features are `std`, `color`, `help`, `usage`, `error-context`, `suggestions`.
  Keep `error-context` because the implementation needs `Error::get(ContextKind)` to build
  the product's own error page. `color` pulls `anstream`/`anstyle`, consistent with
  ADR-005's replacement for `rich`; it does not add a second terminal stack.
- Add `wrap_help` if help wrapping to `COLUMNS` matters (see trap 10).
- Do **not** enable `env` (see trap 11). Do not enable `derive` unless desired: the CLI is
  seven fixed subcommands and the builder API gives direct control over option names,
  required flags, value parsers, and error context. If derive is used, pin `clap_derive`
  4.6.9 and keep the same explicit attributes described below.
- `clap_complete` 4.6.12 exists but the original has no completion feature; do not add it
  without a requirement.

The choice stands; the traps below are implementation requirements, not reasons to
supersede ADR-005. ADR-003 and ADR-004 already allow the two deliberate breaks this
research identifies (`--json=value` boolean spelling and clap's plain help layout) if the
owner chooses not to reproduce them.

## Alternatives compared

| Crate (latest stable)                        | Last release | What it offers                                                                                                                                                                                                                                                                                                                                                          | Why it falls short here                                                                                                                                                                                                           |
| -------------------------------------------- | ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`clap` 4.6.10**                            | 2026-11-24   | Builder and derive APIs, subcommands, help/version, error kinds and context, suggestions, styles, optional `wrap_help` (terminal width and `COLUMNS` fallback), custom `value_parser`, `try_get_matches` that returns errors instead of exiting. `Error::exit_code()` is 2 for stderr errors and 0 for `DisplayHelp`/`DisplayVersion` — the original's exit-code split. | Selected. Needs explicit handling for the original's error page, bare version output, no-`help`-subcommand rule, and no-arg help.                                                                                                 |
| `bpaf` 0.9.29                                | 2026-11-12   | Derive and combinator APIs, help rendering, optional completion and docgen.                                                                                                                                                                                                                                                                                             | Its `ParseFailure::Stderr` is documented as exit code **1**, not the original's 2; help/error layout is its own model and would still need a custom renderer; fewer structured error hooks than clap's `ErrorKind`/`ContextKind`. |
| `argh` 0.1.19                                | 2026-03-16   | Small derive-only parser for the Fuchsia commandline specification.                                                                                                                                                                                                                                                                                                     | `from_env` prints its own error and exits **1** on parse failure (verified in `argh/src/lib.rs`), and it has no color, suggestions, or width-aware help; `try_from_args` exists but the feature set is still narrower than clap.  |
| `lexopt` 0.3.2                               | 2026-02-28   | Minimal tokenizer only.                                                                                                                                                                                                                                                                                                                                                 | Generates no help, usage, version, subcommand dispatch, or error text; all of that would be new hand-written code and would re-create clap's surface poorly.                                                                      |
| `pico-args` 0.5.0                            | 2022-06-04   | Tiny token scanner.                                                                                                                                                                                                                                                                                                                                                     | Same gap as `lexopt`, plus stale since 2022.                                                                                                                                                                                      |
| `gumdrop` 0.8.1                              | 2022-03-09   | Small derive parser.                                                                                                                                                                                                                                                                                                                                                    | Stale since 2022; no structured error kinds, suggestions, width handling, or maintained `ValueParser`.                                                                                                                            |
| Hand-written parser over `std::env::args_os` | —            | Full control.                                                                                                                                                                                                                                                                                                                                                           | Re-implements help, usage, suggestions, error context and terminal width for seven commands; more code to maintain and test than the mapping below.                                                                               |

## What the original actually uses from Cyclopts

Inventory from `cli/application.py` and `cli/options.py`:

- `App(name=..., help=__doc__, version=_release_version, print_error=False,
exit_on_error=False, result_action="return_value", help_format="rich")`
  (`application.py:396-405`).
- Seven `@app.command(name=...)` functions, keyword-only parameters (`application.py:407-495`).
- `Parameter(help=..., name=..., negative=False, show_default=False, converter=...,
validator=Number(...))` (`application.py:410-421, 467-473`; `options.py`).
- `CycloptsError` caught in `main()` and converted to a product `Failure`
  (`application.py:500-522`).
- `--internal-*` service modes intercepted before Cyclopts and dispatched by
  `_run_internal` (`application.py:503-504, 525-556`; `serving/roles.py:8-11`).
- Product-owned rendering: `outcome.Failure` exit code 2 and `presentation.error`
  (`outcome.py:57-65, 177-179`; `presentation.py:23-32`).

The CLI never uses Cyclopts environment-variable binding (`env_var`, `config=Env(...)`),
auto-negated boolean flags, positional arguments, `Literal`/enum choices, counting flags,
or shell completion.

## Construct mapping (Cyclopts → clap)

| Cyclopts construct / original location                                                                                                             | clap construct                                                                                                                                                                                                                                                                |
| -------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `App(name="openai-responses-proxy", help=__doc__)` (`application.py:396-399`)                                                                      | `Command::new("openai-responses-proxy").bin_name("openai-responses-proxy").about(...)`. Set `bin_name` so usage/help always say `openai-responses-proxy`, matching recorded output.                                                                                           |
| `version=_release_version` (`application.py:400, 89-103`)                                                                                          | Do not use clap's auto version flag (it adds `-V` and prints `name version`). `disable_version_flag(true)`; handle `--version` explicitly and print only the version string (trap 1).                                                                                         |
| `print_error=False`, `exit_on_error=False`, `result_action="return_value"` (`application.py:401-403`)                                              | `try_get_matches_from(...)` returning `Result<ArgMatches, clap::Error>`; the binary owns all printing and exit codes. Never call `Error::exit()`/`Error::print()`.                                                                                                            |
| `help_format="rich"` (`application.py:404`)                                                                                                        | clap's default help (`help` feature), optionally styled with `Command::styles`; see trap 10 for the layout change and `wrap_help`.                                                                                                                                            |
| `@app.command(name="install")` etc. (`application.py:407-495`)                                                                                     | `.subcommand(Command::new("install").about(...))` for each of the seven `PUBLIC_COMMANDS` (`application.py:35-37`). `infer_subcommands(false)` (default); `disable_help_subcommand(true)`; leave `subcommand_required(false)` and handle no-subcommand manually (traps 3, 9). |
| Keyword-only parameter `asset: Path` (`application.py:410-415`)                                                                                    | `.arg(Arg::new("asset").long("asset").required(true).value_name("PATH").value_parser(value_parser!(PathBuf)))`. No positional arguments anywhere.                                                                                                                             |
| `Parameter(name="--trust-anchor", help=...)` (`application.py:416-421`)                                                                            | `.long("trust-anchor").value_name("PATH").required(true).help("Trusted SSH allowed-signers file.")`.                                                                                                                                                                          |
| `Parameter(name="--to-release", help=...)` (`application.py:467-473`)                                                                              | `.long("to-release").required(true).value_name("STR").help("Exact installed or retained release to select.")`.                                                                                                                                                                |
| `JSON` / `PURGE` with `Parameter(name="--json" \| "--purge", negative=False, show_default=False)` (`options.py:15-23, 74-82`)                      | `Arg::new("json").long("json").action(ArgAction::SetTrue)` (and `purge` likewise). Do not add `--no-json`/`--no-purge`. See trap 6 for the `--json=false` difference.                                                                                                         |
| `PORT` with `converter=_decimal_port`, `validator=Number(gte=1, lte=65535)`, default `8792` (`options.py:32-65`; `application.py:424`)             | `.long("port").value_name("INT").default_value("8792").value_parser(parse_port)` where `parse_port` performs both the decimal-digits converter and the range check (trap 4).                                                                                                  |
| `TIMEOUT` with `name="--timeout-seconds"`, `Number(gt=0, lte=3600)`, default `30.0` (`options.py:66-73`; `application.py:425`)                     | `.long("timeout-seconds").value_name("FLOAT").default_value("30.0").value_parser(parse_timeout)` (trap 4).                                                                                                                                                                    |
| `Parameter(help=...)`                                                                                                                              | `Arg::help(...)` / `Command::about(...)`. Help strings from the original can be carried over verbatim; the layout around them changes (trap 10).                                                                                                                              |
| `CycloptsError` catch (`application.py:513-521`)                                                                                                   | `Err(err)` from `try_get_matches_from`; inspect `err.kind()` and `err.get(ContextKind::...)`; build the product `Failure` (`code="usage_error"`, `next_command`, exit 2) and render it through the ported presentation (trap 12).                                             |
| `main()` pre-check for unknown command and `--internal-*` (`application.py:503-510`)                                                               | Keep as Rust code before clap parsing, not as clap subcommands (traps 2, 14).                                                                                                                                                                                                 |
| `main()`'s `"--json" in arguments` (`application.py:508, 517`)                                                                                     | Compute `as_json` from the raw argument vector before parsing (trap 7).                                                                                                                                                                                                       |
| `--internal-listener`, `--internal-watchdog`, `--internal-handoff-child`, `--internal-prewarm` (`application.py:529-556`; `serving/roles.py:8-11`) | Plain `argv[0]` dispatch before clap. Not hidden clap args/subcommands: `_run_internal` requires exactly one argument, ignores `--json`, and has its own exit code 1 path.                                                                                                    |
| `outcome.Failure.exit_code == 2`, doctor unhealthy exit 1 (`outcome.py:57-65, 254`)                                                                | Product-owned exit codes. clap only supplies parse-error exit code 2 via `Error::exit_code()`; command failures stay in the command layer.                                                                                                                                    |

## Semantic traps

Each trap names the original code path that depends on the behavior.

### 1. Help and version output and exit codes

Original: `application.py:396-405, 500-522`; recorded `help`, `help-short`, `no-args`,
`version`, and each `*-help` case (all `status.code = 0`; help and version on stdout).
`version.stdout` is the bare version string (`8.0.11`), with no program name. Help and
version are not errors; `main()` returns 0 because `help_print`/`version_print` returns
`None`.

clap behavior:

- `--help`/`-h` and `--version`/`-V` are reported as `Err(clap::Error)` with kinds
  `DisplayHelp` and `DisplayVersion`; `Error::use_stderr()` is false for those two kinds
  and `Error::exit_code()` returns 0 (`clap_builder/src/error/mod.rs:218-239`). Treat those
  two kinds as success, print to stdout, return 0. Do not treat every `Err` as exit 2.
- clap's auto version flag is `-V, --version` (`Arg::short` docs) and its rendered text is
  `"{display_name} {version}\n"` (`clap_builder/src/builder/command.rs:4891-4912`).
  Both differ from the original. Use `disable_version_flag(true)` and handle `--version`
  yourself (or define `--version` as a `SetTrue` arg and print `identity::VERSION`), so
  `-V` remains an unknown option and the output stays bare.
- The scaffold `crates/cli/src/main.rs` currently accepts `-V` and prints
  `openai-responses-proxy {VERSION}`; it must change when the CLI unit is ported.
- Version source: `_release_version` (`application.py:89-103`) checks a bundle `VERSION`,
  a source-tree `VERSION`, then package metadata. The Rust identity exposes
  `identity::VERSION` from `CARGO_PKG_VERSION`, with a test tying it to `VERSION`
  (`crates/runtime/src/lib.rs`). `Command::version` can take a runtime `Str` if needed,
  but bare output still requires manual printing.
- Cyclopts intercepts `--help`/`--version` anywhere before the `--` delimiter
  (`core.py:1890-1933, 3368-3383`), so `status --version` prints the version and
  `status -- --version` does not. With clap, the version flag lives on the root by default;
  if parity for `status --version` is wanted, pre-scan for `--version` before `--` (or add
  it to every subcommand with `.global` — which would also allow other placements, so a
  pre-scan is closer to Cyclopts).
- Help ordering differs: Cyclopts lets a help flag anywhere before `--` win, including
  `status --bogus --help`; clap processes tokens in order and can report the earlier
  unknown option. Not covered by recorded cases; decide intentionally.

### 2. Unknown command and unknown option behavior

Original unknown command: `main()` checks the first argument before Cyclopts: if it does
not start with `-` and is not in `PUBLIC_COMMANDS`, it returns `_error("unknown command:
<arg>", as_json="--json" in arguments, next_command=product_identity.command("--help"))`
with exit 2 (`application.py:505-510`; `outcome.py:57-65`). Recorded `unknown-command.stderr`
shows `Problem  unknown command: bogus`, `Next  openai-responses-proxy --help`, no
suggestion. Because this runs first, `help`, `statusx`, and `bogus` all take this path.

Original unknown option: Cyclopts raises `UnknownOptionError`; the message is
`Unknown option: --bogus.` (`exceptions.py:272-300`; recorded `status-unknown-option.stderr`).
`main()` catches `CycloptsError`, chooses `next_command` from
`arguments[0] in PUBLIC_COMMANDS` — `openai-responses-proxy status --help` for
`status --bogus`, root `--help` otherwise — and exits 2 (`application.py:513-521`).

clap behavior: unknown options yield `ErrorKind::UnknownArgument`; an unknown subcommand
that is close to a real one yields `ErrorKind::InvalidSubcommand`, otherwise
`UnknownArgument` (docs.rs `ErrorKind`). Both return exit code 2. clap's message is
`unexpected argument '...' found` and the `suggestions` feature adds tips such as a similar
argument or `use '-- --bogus'`.

Required handling: keep the original's `main()` pre-check for unknown commands so the
message, `next_command`, and absence of suggestions match. For unknown options, intercept
`Err` and render through the product presentation; derive `next_command` from the raw
first argument, not from clap's parsed state. If message wording must match, disable the
`suggestions` feature and build the message from `ContextKind::InvalidArg`; if ADR-004's
wording latitude is applied, clap's first line can be used as the `Problem` text instead.

### 3. No arguments and the auto `help` subcommand

Original: no arguments prints root help to stdout and exits 0 (recorded `no-args.toml`,
`status.code = 0`; Cyclopts falls back to `help_print` when there is no default command,
`core.py:2046-2052`). `openai-responses-proxy help` is an unknown command (the `main()`
pre-check above).

clap behavior: `subcommand_required(true)` produces `MissingSubcommand` on stderr with
exit 2; `arg_required_else_help(true)` produces
`DisplayHelpOnMissingArgumentOrSubcommand`, which `Error::stream()` sends to stderr and
`Error::exit_code()` returns 2 (`error/mod.rs:218-239`). Neither matches. Leave the root
subcommand optional; when `try_get_matches_from` succeeds with
`matches.subcommand_name().is_none()`, render root help to stdout and return 0. Also call
`disable_help_subcommand(true)` (it propagates to children, per docs) so clap never adds
its own `help` subcommand.

### 4. Value validation errors and exact value grammars

Original port (`options.py:32-65`): `_decimal_port` accepts only ASCII decimal digits
(`text.isascii() and text.isdecimal()`), strips leading zeros, rejects more than five
significant digits with `a port is at most 65535`, then `Number(gte=1, lte=65535)` rejects
out-of-range values with `Must be >= 1.` / `Must be <= 65535.`. Consequences:

- `"0080"` is 80; `"0000001"` is 1; `"000000"` is 0 and fails `>= 1`;
  `"65536"` and `"99999"` fail `<= 65535`; `"123456"` fails at the converter with the
  five-digit message.
- `"+80"`, `"8.5"`, `"0x50"`, `"1_0"`, `" 80"`, non-ASCII digits, and empty input fail
  with `Invalid value for --port: a port is a whole number written in decimal digits`
  (recorded `status-port-not-number.stderr`). Out-of-range messages are recorded in
  `status-port-zero.stderr`, `status-port-too-large.stderr`, and
  `status-json-port-zero.stderr`.

Original timeout (`options.py:66-73`; `application.py:120-124`): Python `float` conversion,
then `Number(gt=0, lte=3600)`. `Number` explicitly treats NaN as out of bounds
(`validators/_number.py`), so NaN and non-positive values give `Must be > 0.`; values above
3600 and `inf` give `Must be <= 3600.`. Python's `float` accepts forms Rust's
`f64::from_str` rejects (`1_000`, Unicode digits) and both accept `inf`/`nan` syntax.

clap behavior: a custom `value_parser` closure `Fn(&str) -> Result<T, String>` produces
`ErrorKind::ValueValidation`; clap wraps the returned string as
`invalid value '<v>' for '--port <PORT>': <message>`. clap has no separate converter and
validator stages, so one Rust parser function must implement both the decimal grammar and
the range check. Do not use `value_parser!(u16).range(1..=65535)` for the port: Rust's
`u16::from_str` accepts a leading `+` (so `+80` would pass where the original rejects it),
and its range messages differ. For the timeout, do not use bare `value_parser!(f64)`:
Rust accepts `inf` and `NaN`, which must be rejected explicitly before the range check.
Keep the default text `30.0` via `default_value("30.0")` so the help shows the same
default as the original.

Original error forms: converter failures are `Invalid value for --port: <message>`
(Cyclopts `CoercionError` branch with an explicit message, `exceptions.py:360-384`);
validator failures are `Invalid value "<value>" for --port. Must be ...`
(`ValidationError`, `exceptions.py:217-270`). clap produces one form. If exact recorded
messages are kept, the product's `Failure` renderer can format from the value parser's
error text; otherwise record the wording change under ADR-004.

### 5. Missing required arguments and missing values

Original: `install` requires `--asset` and `--trust-anchor`; `rollback` requires
`--to-release` (`application.py:410-421, 467-473`). Cyclopts raises
`MissingArgumentError` with `Command "install" parameter --asset requires an argument.`
and `Command "rollback" parameter --to-release requires an argument.` (recorded
`install-missing-asset.stderr`, `rollback-missing-release.stderr`, exit 2).

clap behavior: `.required(true)` gives `ErrorKind::MissingRequiredArgument` with clap's
own list wording; `--asset` at end of input gives `a value is required for '--asset <PATH>'
but none was supplied`; both exit 2. Map these kinds into the product error page. Do not
add existence checks for `--asset`/`--trust-anchor`: the original parses any path and
fails later in the lifecycle (`install-json-missing-asset` case).

### 6. Boolean flags (`--json`, `--purge`) and `negative=False`

Original: `options.py:15-23, 74-82` sets `Parameter(negative=False, show_default=False)`.
In Cyclopts `negative=False` disables the default `--no-json`/`--no-purge` spelling
(`parameter.py:454-505`). However, Cyclopts also accepts `--json=true`, `--json=false`,
`--json=1`, `--json=yes`, etc. because a flag with an attached `=value` is coerced by
`_bool` (`bind.py:870-900`; `_convert.py:110-118`, accepted words: `yes/y/1/true/t` and
`no/n/0/false/f`, case-insensitive). `--json false` (space) does not consume `false`.

clap behavior: `ArgAction::SetTrue` accepts only the bare flag and rejects
`--json=true`/`--json=false` with exit 2. Two mappings:

1. Simple: `ArgAction::SetTrue`, dropping the `=value` boolean spellings as an intentional
   ADR-003 grammar break. The documented CLI only shows bare `--json`/`--purge`.
2. Exact: `num_args(0..=1).require_equals(true).default_missing_value("true")
.default_value("false").value_parser(value_parser!(bool)).hide_default_value(true)`.
   clap's bool parser accepts `y/yes/t/true/on/1` and `n/no/f/false/off/0`
   (`util/str_to_bool.rs`), which is slightly wider than Cyclopts (adds `on`/`off`), and
   `require_equals` preserves the "space value is not consumed" behavior.

Recommendation: option 1 unless a recorded case requires `--json=false`; record the break.

### 7. Option placement and global options

Original: every option is defined on its command function; the root has only help and
version. `status --json` and `status --port 8792 --json` work; `--json status` is a root
unknown option (`application.py:437-442`; `main()` treats the first token as a command
only if it is in `PUBLIC_COMMANDS`). Yet the error renderer chooses JSON when `--json`
appears **anywhere** in the raw arguments (`as_json="--json" in arguments`,
`application.py:508, 517`), even before the command or after `--`.

clap behavior: keep all options on their subcommands and do not use `.global(true)`;
then `--json status` fails at the root exactly as in the original. Compute `as_json` from
the raw `argv` slice (exact token equality `--json`) before calling clap, never from
`ArgMatches`, so the original's raw-membership rule is preserved.

### 8. `--` end-of-options handling

Original: Cyclopts' `end_of_options_delimiter` defaults to `--` (`bind.py:126`;
`core.py:1376-1378`). Tokens after `--` are not options and help/version flags there are
not intercepted (`core.py:3368-3383`). Since no command accepts positionals, `status --
--json` reaches unused-token handling and fails with exit 2; because `--json` is still in
the raw argument list, the error is rendered as JSON (`application.py:517`).

clap behavior: `--` ends option parsing; following tokens are positional and, with no
positionals defined, clap reports `UnknownArgument` with exit 2. `--json` after `--` does
not set `json_output`, which matches; the raw-argv rule in trap 7 still selects JSON
output. `--` before a subcommand (`openai-responses-proxy -- status`) is an error in both
(Cyclopts leaves a positional at a command-less root; clap rejects the unexpected
argument), exit 2.

### 9. Subcommand parsing and internal service modes

Original: seven explicit names (`application.py:35-37, 407-495`). Cyclopts resolves
commands by exact dictionary lookup (`core.py:1220-1225`), no prefix matching, and
case-sensitive. clap defaults match (`infer_subcommands(false)`); keep it off.

Internal modes: `main()` checks `arguments[0].startswith("--internal-")` before any
Cyclopts parsing (`application.py:503-504`) and calls `_run_internal`
(`application.py:529-556`):

- exactly one argument is required; extra arguments produce
  `internal service mode accepts no additional arguments`, exit 2, `as_json=False`, next
  command `openai-responses-proxy doctor` (the `_error` default);
- `--internal-prewarm` returns 0 without activation;
- unknown mode produces `unknown internal service mode`, exit 2, `as_json=False`;
- activation failure renders the product error with `as_json=False` and returns **1**
  (`_INTERNAL_START_FAILURE`), not 2;
- the listener, handoff-child, and watchdog modes run the serving/watchdog code.

Keep this as pre-dispatch in the Rust binary. Do not model it as hidden clap subcommands:
clap would not enforce the single-argument rule the same way, would let `--json` influence
errors, and its error exit code is 2 rather than the activation-failure exit 1.

### 10. Rich-formatted help

Original: `help_format="rich"` (`application.py:404`) with `rich.Console()`; recorded help
shows rounded box drawing, a `Commands` table sorted alphabetically, a `Parameters` table
with a `*` column for required options, `[required]`, `[default: 8792]`, `[default: 30.0]`,
and wrapping at `COLUMNS=80` (the recorded environment sets `COLUMNS=80`).

clap behavior: default help uses plain `Usage:`, `Commands:`, `Options:` sections,
`-h, --help`, and no box drawing or `*` column. clap's `wrap_help` feature reads terminal
size and falls back to the `COLUMNS`/`LINES` environment variables when not a TTY
(`clap_builder/src/output/help_template.rs:1118-1126`), so the recorded `COLUMNS=80`
wrapping is honored only with `wrap_help`; without it the default width is 100
(`Command::term_width` docs).

Reproducing the box layout would require a custom help renderer built from clap's command
model; clap's `help_template` and `Styles` do not draw boxes. ADR-004 allows CLI help text
to change. Recommendation: use clap's default help with the original `about` and `help`
strings, enable `wrap_help`, and record the layout change. If `app replay` compares the
existing `help*.stdout` fixtures byte-for-byte, either accept and record the intentional
break or add a small renderer later; do not build the renderer speculatively.

### 11. Environment-variable prefixing

Original: no CLI option reads an environment variable. `Parameter(env_var=...)` is unset
in `options.py` and `application.py`, and `App(...)` is constructed without a Cyclopts
config/`Env` source (`application.py:396-405`). The `OPENAI_RESPONSES_PROXY_*` variables
(`product_identity.environment_name`) are consumed by `runtime/config.py` for runtime
settings (`HOME`, `STATE_HOME`, `PROXY_PORT`, timeouts, log sizes, and so on). The CLI's
`--port` default is the constant `runtime_context.DEFAULT_PORT` = `config.DEFAULT_PORT` =
8792 (`runtime/config.py:66`; `lifecycle/context.py:19, 48, 106`), not
`OPENAI_RESPONSES_PROXY_PROXY_PORT`.

clap behavior: `Arg::env` exists only with the `env` feature and only when explicitly
attached. Leave `env` off and do not attach it; otherwise `OPENAI_RESPONSES_PROXY_PROXY_PORT`
would silently override `--port`, contradicting the original. The recorded cases set
`OPENAI_RESPONSES_PROXY_HOME` and `OPENAI_RESPONSES_PROXY_STATE_HOME`; those belong to the
runtime context, not the parser.

### 12. Error message format, JSON projection, and exit code 2

Original rendering: every `_error` call builds `outcome.Failure(code="usage_error",
problem=message, next_command=..., exit_code=2)` and `_render` either prints
`{"error": {"code": ..., "message": ..., "next": ...}}` to stderr with
`json.dumps(..., sort_keys=True)` (Python default separators: `", "` and `": "`) or the
human page `OpenAI Responses Proxy  Action required` with a 40-hyphen rule, `Problem` row,
and `Next` command (`application.py:337-376`; `presentation.py:23-32, 177-179`). Recorded
`status-json-port-zero.stderr` shows the exact JSON spacing and key order.

clap behavior: `Error`'s `Display`/`render()` produces clap's own format (`error: ...`,
optional `tip:`, `Usage:`, `For more information, try '--help'.` —
`clap_builder/src/error/format.rs`). Do not print it directly. Catch `clap::Error`, use
`kind()` and `get(ContextKind::InvalidArg/InvalidValue/InvalidSubcommand/...)` (the
`error-context` feature is on by default) to obtain the offending token/value, then build
the product's `Failure` and render it through the ported presentation. `Error::exit_code()`
gives 2 for stderr errors and 0 for help/version; the product's `_error` is always 2.

If recorded JSON fixtures are compared byte-for-byte, match Python's `json.dumps`
separators and sorted keys; `serde_json::to_string` uses compact separators and a
different key order. This is a product presentation choice, not a clap setting.

Exit-code map to preserve:

- 0: help (including no arguments), version, successful command; doctor healthy also 0.
- 1: doctor unhealthy (`outcome.py:254`); internal service activation failure
  (`application.py:525-542`).
- 2: all `_error` failures: unknown command/option, missing/extra arguments, value
  validation, product `ProductError` failures (`_execute`, `application.py:379-393`), and
  unexpected exceptions (`internal_error`). clap covers only the parse-error subset; the
  command layer keeps its own 2 for business failures.

### 13. Hyphen values

Original: `Parameter(allow_leading_hyphen)` defaults to `False` (`parameter.py:385-388`),
so `--foo`-like tokens are options and are not consumed as values. But Cyclopts'
`is_option_like` treats numeric tokens as non-options even without that flag: negative
numbers, base-prefixed negative integers (`-0xFF`), negative fractions (`-1/2`), and slices
(`-10:`) (`utils.py:251-291`). Therefore:

- `--timeout-seconds -1` passes `-1` to the validator and fails with
  `Must be > 0.`;
- `--port -1` passes `-1` to `_decimal_port` and fails with the decimal-digits message;
- `--to-release -1` and `--asset -1` consume `-1` as the value;
- `--asset --json` and `--asset -foo` do not consume the next token as a value
  (missing argument/unknown option handling).

clap behavior: a token starting with `-` is treated as a flag/unknown unless the argument
has `allow_hyphen_values(true)` or `allow_negative_numbers(true)` (docs; parser logic in
`clap_builder/src/parser/parser.rs:894`). `allow_negative_numbers(true)` accepts only
number-like tokens (`-3`, `-0.3`, `-1e2` per `clap_lex/src/lib.rs:316-321, 492-522`), not
`-0xFF` or `-1/2`; it does not swallow known flags. `allow_hyphen_values(true)` would
swallow `--json` after `--to-release` or `--asset`, breaking missing-value handling (clap
docs warn that prior args with `allow_hyphen_values` take precedence over known flags).

Recommendation: set `allow_negative_numbers(true)` on `--port` and `--timeout-seconds`
(required so `-1` reaches the validators and produces the original error classes), and
consider it on `--asset`, `--trust-anchor`, and `--to-release` to match `-1` consumption.
Never set `allow_hyphen_values(true)` on these options. The `-0xFF`/`-1/2` gap is a minor
grammar difference to record under ADR-003 unless a case needs it.

### 14. Repeated options

Original: Cyclopts raises `RepeatArgumentError` (`Parameter <name> specified multiple
times.`, `argument/_argument.py:712-748`; `exceptions.py:710-720`) for a repeated scalar
or flag unless `allow_repeating=True` (not used). clap's `Set` and `SetTrue` actions also
return `ArgumentConflict` ("cannot be used multiple times") on a repeat unless
`args_override_self(true)` (`parser.rs:1199-1216, 1243-1260`). Keep clap's default; only
the wording differs.

## Recommended clap configuration summary

- Root: `.name("openai-responses-proxy").bin_name("openai-responses-proxy")
.about(...)`; `disable_version_flag(true)`, `disable_help_subcommand(true)`;
  no `subcommand_required`, no `arg_required_else_help`; manual no-subcommand help.
- Seven subcommands with the exact names in `PUBLIC_COMMANDS`; `infer_subcommands(false)`.
- Per-subcommand options exactly as in the mapping table; no `.global(true)`; no `.env(...)`.
- Custom value parsers for `--port` and `--timeout-seconds`; `allow_negative_numbers(true)`
  on value options; `ArgAction::SetTrue` for `--json` and `--purge`.
- Parse with `try_get_matches_from`; catch `Error`: `DisplayHelp`/`DisplayVersion` → stdout,
  exit 0; everything else → product `Failure` (`usage_error`, computed `next_command`,
  exit 2) rendered by the ported presentation; `as_json` computed from raw `argv`.
- Pre-dispatch before clap for the `main()` unknown-command check and all
  `--internal-*` modes.
- Enable `wrap_help`; decide whether to keep `suggestions` (wording parity vs tips).

## Still needs a recorded case to prove

- Boolean `=value` forms: `status --json=false`, `status --json=true`, `status --json 0`,
  `status --no-json`, and `uninstall --purge=false`.
- Hyphen values: `status --port -1`, `status --timeout-seconds -1`,
  `status --timeout-seconds inf`, `status --timeout-seconds NaN`,
  `status --timeout-seconds 3600.5`, `status --timeout-seconds +5`,
  `status --timeout-seconds 1_0`; `install --asset -1 ...`, `rollback --to-release -1`,
  `install --asset --json --trust-anchor x`, `install --asset -foo --trust-anchor x`.
- `--` handling: `status -- --json`, `status -- --help`, `status -- bogus`,
  `status --version`, `status -- --version`, root `-- status`.
- Help/version placement: `--help status`, `status --bogus --help`,
  `status --help --bogus`, `--version status`, `-V` (should be unknown), `status -V`.
- Unknown-command/option parity: `statusx` (close match), `status --jsn` (close option),
  `--json status`, `--json bogus`, `status --json --bogus` (does the JSON error path hold).
- Repeated options: `status --json --json`, `status --port 1 --port 2`.
- Internal modes: `--internal-listener extra`, `--internal-unknown`,
  `--internal-prewarm --json`, `--internal-listener --json` (as_json must stay false), and
  an activation failure to confirm exit 1.
- Presentation acceptance: whether the existing `help*.stdout` and JSON stderr fixtures
  are compared byte-for-byte by `app replay`; if yes, record the intentional breaks under
  ADR-004 or keep the exact formatting; also confirm the bare version string and its
  source in a packaged release.
- `--port` grammar edge cases not yet recorded: leading zeros (`00080`), `+80`, `123456`,
  `000000`; `--timeout-seconds` default display `30.0` in help.
