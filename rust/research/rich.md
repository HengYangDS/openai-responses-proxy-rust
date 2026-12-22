# Research: replacing rich with Rust terminal output crates

Status: research complete (2026-12-20). Scope: the `rich==15.0.0` dependency in
`reference/openai-responses-proxy/src/openai_responses_proxy/cli/` and the candidates
`anstream` and `owo-colors` named in ADR-005 (`rust/DECISIONS.md`), plus `console`,
`comfy-table`, and clap's built-in styling and help.

Primary sources read for this note:

- Original code: `cli/application.py`, `cli/presentation.py`, `cli/outcome.py`,
  `cli/options.py`, `product_identity.py`, `pyproject.toml`; recorded CLI cases in
  `rust/app-cases/` (34 cases, all with `COLUMNS=80` and no TTY).
- rich 15.0.0 source (`rich/console.py`, `rich/table.py`, `rich/panel.py`,
  `rich/_palettes.py`, `rich/color.py`) and Cyclopts `v5.8.1` (`core.py`, `help.py`,
  `utils.py`).
- crates.io API for versions on 2026-12-20; source tags for `clap` `v4.6.10`
  (`clap_builder/src/output/help_template.rs`, `output/help.rs`, `error/format.rs`,
  `builder/command.rs`), `anstream` 1.0.1 (`src/auto.rs`, `src/strip.rs`,
  `src/lib.rs`), `anstyle-query` 1.1.6, `terminal_size` 0.4.4
  (`src/unix.rs`), `unicode-width` 0.2.3, `owo-colors` `v4.4.2`,
  `supports-color` 3.0.2, `console` `0.16.8`, `comfy-table` `v8.0.1`.

## Decision

**Chosen crates (latest stable on 2026-12-20):**

| Crate           | Version  | Published  | Role                                                                                                                                                                    |
| --------------- | -------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `clap`          | `4.6.10` | 2026-11-24 | Parser, help/version, error kinds; default features include `color` (pulls `anstream`/`anstyle`). Add `wrap_help` only if wrapping to `COLUMNS` is wanted (see trap 2). |
| `anstream`      | `1.0.1`  | 2026-12-02 | Only direct terminal stream wrapper, if the Rust code writes its own styled output; otherwise transitive through clap.                                                  |
| `anstyle`       | `1.0.15` | 2026-12-02 | Style values for any direct styled output and for `clap::Command::styles`; transitive through clap.                                                                     |
| `terminal_size` | `0.4.4`  | 2026-03-23 | Terminal width probe for the width resolver (also transitive via clap's `wrap_help`).                                                                                   |
| `unicode-width` | `0.2.3`  | 2026-10-28 | Display width for `presentation._width` and for padding/wrapping of product pages.                                                                                      |

Recommended dependency shape in `rust/crates/cli/Cargo.toml`:

```toml
clap = { version = "=4.6.10", features = ["wrap_help"] }
unicode-width = "=0.2.3"
# Direct only if the CLI itself writes styled text or wraps streams:
# anstream = "=1.0.1"
# anstyle = "=1.0.15"
# terminal_size = "=0.4.4"
```

- Keep clap's default features (`std`, `color`, `help`, `usage`, `error-context`,
  `suggestions`). `color` brings `anstream` 1.0.1 and `anstyle` 1.0.15; no second
  terminal stack is added.
- **Drop `owo-colors` from the direct dependency set.** ADR-005's `anstream` stands;
  `owo-colors` is redundant for this product (see alternatives). If a direct styling
  macro is ever wanted, use `anstyle` values rendered through `anstream`; do not mix
  `owo-colors`' own detection.
- No `console`, no `comfy-table`, no `rich`-style layout crate. The product's own pages
  (`presentation.py`) are plain text with a 12-column label layout, not tables or
  panels. The only table/panel output in the original is Cyclopts' `help_format="rich"`
  help, which is owned by the CLI/help layer.

**Confirmation of ADR-005:** `anstream` is the right replacement for rich's stream
handling (TTY detection, color stripping, color choice). `owo-colors` is not needed as a
direct dependency: the original uses no rich color markup of its own, only the styles
Cyclopts applies to help/version/error text, which clap styles through `anstyle` +
`anstream`. Keeping `owo-colors` would introduce a second, differently-behaving color
detection policy (see trap 1).

## What the original actually uses from rich

Rich is imported in exactly one place: `cli/application.py`.

- `from rich.console import Console`
- `Console()` passed as `console=` to the Cyclopts app, and `Console(stderr=True)` as
  `error_console=`.
- `App(..., help_format="rich")` (Cyclopts 5.8.1). This is the only rich rendering
  actually exercised: help and version output.
- `print_error=False`, `exit_on_error=False`, `result_action="return_value"`. Errors
  raise `CycloptsError` and are caught by `main()`, which renders the product's own
  plain `Action required` page via `presentation.error()` on stderr. The
  `Console(stderr=True)` error console is therefore effectively unused for errors.
- `cli/presentation.py` uses **no rich at all**: plain `print()` of strings assembled by
  `_page()` with `_LABEL_WIDTH = 12`, `_COLUMN_GAP = 2`, `_RULE = "-" * 40`, and
  `_width()` computed with `unicodedata.east_asian_width` (F/W = 2, else 1). Success
  pages go to stdout; `presentation.error()` goes to stderr. `pending_handoff_wait` is
  printed to stderr with flush only when not `--json`.
- `cli/outcome.py` and `cli/options.py` use no rich.

Features exercised by `help_format="rich"` (verified from Cyclopts `v5.8.1` and rich
15.0.0):

| rich feature       | How it is used                                                                                                                                                                                                                                                                                                                                                 |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Console streams    | `Console()` (stdout) and `Console(stderr=True)`; help/version on stdout, parse errors on stderr.                                                                                                                                                                                                                                                               |
| Width detection    | rich `Console.size`: explicit `_width`/`_height`, else dumb-terminal 80x25, else `os.get_terminal_size` probing stdin, stdout, stderr (Unix), else `COLUMNS`/`LINES` env if `isdigit()`, else 80x25. `COLUMNS` overrides a detected terminal size.                                                                                                             |
| Terminal detection | rich `is_terminal`: `TTY_COMPATIBLE` (`"0"`/`"1"`), then `FORCE_COLOR` (present non-empty = true, empty = false), else `file.isatty()`.                                                                                                                                                                                                                        |
| Color system       | None if not terminal or dumb (`TERM` in `dumb`/`unknown`); else `COLORTERM` `truecolor`/`24bit` = TRUECOLOR, else `TERM` suffix mapping, default STANDARD. `NO_COLOR` non-empty strips color from segments. rich has no `CLICOLOR`/`CLICOLOR_FORCE` handling.                                                                                                  |
| Markup             | `markup=True` by default, but Cyclopts passes `Text` objects to rich, and presentation uses plain `print()`. Brackets such as `[required]`, `[default: 8792]`, `[default: 30.0]` and user error text are literal.                                                                                                                                              |
| Styles             | Usage line bold (`cyclopts.usage`); panel border `ROUNDED`, padding `(0,1)`, `expand=True`, title `Commands`/`Parameters`, `border_style "none"`; table `padding (0,2,0,0)`, no header; name column cyan, max width `ceil(console.width * 0.35)` (28 at 80); metadata styles `required_marker` red bold, `default`/`choices`/`env_var` gray58, `required` red. |
| Tables             | Borderless table inside the panel: optional `*` column for required options, name column, description column with overflow fold.                                                                                                                                                                                                                               |
| Panels             | Rounded box around the help table (`╭─ Commands ─...─╮` etc., UTF-8 box drawing).                                                                                                                                                                                                                                                                              |
| Wrapping           | Description column wraps/folds to the remaining width; recorded at `COLUMNS=80`.                                                                                                                                                                                                                                                                               |
| Stderr vs stdout   | Help and version stdout; parse errors stderr (exit 2); product failure pages and failure JSON stderr; success pages and success JSON stdout; doctor failure exit 1 with page on stdout.                                                                                                                                                                        |

Recorded CLI cases: 34 cases, all captured with `COLUMNS=80`, no TTY, and no ANSI
escape bytes in any stdout/stderr fixture. Help outputs (`help`, `help-short`, no-args)
are identical 80-column rounded panels; `install --help` has the `*  ` column; the
non-help help panel has a 13-wide name column; `version.stdout` is the bare version
`8.0.11`; `doctor-not-installed` exits 1 with the page on stdout and empty stderr;
parse errors exit 2 with the `Action required` page on stderr.

## Alternatives compared

| Crate (latest stable)                             | Last release | What it offers                                                                                                                                                                                                                         | Why it falls short here                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`anstream` 1.0.1 + `anstyle` 1.0.15**           | 2026-12-02   | `AutoStream` chooses color per stream using the standard policy (`NO_COLOR`, `CLICOLOR_FORCE`, `CLICOLOR=0`, TTY + `TERM` + `CI`); `StripStream` removes ANSI when color is off; `anstyle` provides style values. Used by clap itself. | Selected. Its policy differs from rich's (trap 1), so the product must document and test one policy.                                                                                                                                                                                                                                                                                                                                                                          |
| **`owo-colors` 4.4.2** (+ `supports-color` 3.0.2) | 2026-11-28   | Compile-time style macros (`OwoColorize`); optional `supports-colors` feature adds `if_supports_color` with its own detection.                                                                                                         | Emits ANSI unconditionally unless `if_supports_color`/`set_override` is used. Its detection (`supports-color` 3.x) checks `FORCE_COLOR` first, then `CLICOLOR_FORCE`, then `NO_COLOR` (value `"0"` allowed), `TERM=dumb`, TTY, `IGNORE_IS_TERMINAL`, `COLORTERM`/`TERM_PROGRAM`/`TERM`/`CLICOLOR`/`CI` — a third precedence order different from both rich and anstream. Adds two `supports-color` major versions (2.x and 3.x) for a product whose own output has no styles. |
| **`console` 0.16.8**                              | 2026-12-07   | `Term::stdout/stderr`, `Style`, `measure_text_width`, `strip_ansi_codes`, `is_term`, `size()`.                                                                                                                                         | A second TTY/color engine alongside clap's anstream. Its color rule is `isatty && NO_COLOR` (any value, including empty, disables) `&& TERM != dumb`, with `CLICOLOR`/`CLICOLOR_FORCE` applied separately; `size()` uses ioctl on that terminal and ignores `COLUMNS`, defaulting to 80. No panel/table layout.                                                                                                                                                               |
| **`comfy-table` 8.0.1**                           | 2026-09-25   | Table layout with presets including `UTF8_FULL.with_rounded_corners()`, dynamic arrangement.                                                                                                                                           | The product has no data tables; the only table is help, which clap owns. Default `tty` feature pulls `crossterm` (README notes an unsafe ioctl in a dependency); `width()` uses `crossterm::terminal::size()` on stdout/stderr only when it is a TTY, with no `COLUMNS` fallback; no `NO_COLOR`/`CLICOLOR` policy; upstream README says the project is in feature freeze and looking for a maintainer.                                                                        |
| **clap 4.6.10 built-in styling/help**             | 2026-11-24   | `Command::styles`, `help_template`, `wrap_help` (`terminal_size` then `COLUMNS`/`LINES` fallback), help on stdout, errors on stderr with exit 2.                                                                                       | Selected for parsing, styling and metadata. Its default layout is plain `Usage:`/`Commands:`/`Options:` with no box drawing or `*` column, and `--version` prints `name version` unless overridden; see traps 2 and 3.                                                                                                                                                                                                                                                        |
| Hand-written ANSI/width code                      | —            | No dependency.                                                                                                                                                                                                                         | Re-implements TTY detection, color precedence, width probing and stripping; more code and tests than using clap's anstream stack.                                                                                                                                                                                                                                                                                                                                             |

## Mapping: rich feature to Rust approach

| Original feature                                                                                          | Rust approach                                                                                                                                                                                                                                                             |
| --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Console()` stdout, `Console(stderr=True)` stderr                                                         | clap writes help/version to stdout and errors to stderr; product pages use `stdout`/`stderr` locks wrapped in `anstream::AutoStream` only if styled output is added. Never route product pages through clap's colorizer.                                                  |
| `help_format="rich"` panel + table                                                                        | clap's command model with original `about`/`help` strings, or a small custom renderer over clap's `Command` if the recorded rich layout must be reproduced byte-for-byte. See trap 2 for the width policy.                                                                |
| Styles (`cyan` names, `red bold` required marker, `gray58` defaults, bold usage)                          | `anstyle::Style` values via `clap::Command::styles` (or the custom renderer). Colors are emitted only when `anstream`'s choice is `Always`; `Never` strips them.                                                                                                          |
| Tables                                                                                                    | No crate. Product pages are fixed-width label/value rows (`presentation._page`); help table is clap/custom renderer.                                                                                                                                                      |
| Panels (rounded box)                                                                                      | No crate. If reproducing recorded help, draw the box in the help renderer with `unicode-width`; otherwise clap's plain sections.                                                                                                                                          |
| Wrapping / description fold                                                                               | clap `wrap_help` for clap help, or own wrapper using `unicode-width`.                                                                                                                                                                                                     |
| Width detection (`COLUMNS` wins over terminal size, probes stdin/stdout/stderr, default 80, dumb = 80x25) | A single resolver: explicit override if set; else `COLUMNS` if `isdigit()`; else `terminal_size::terminal_size()` (stdout, stderr, stdin via rustix ioctl); else 80. Note clap's `wrap_help` order is terminal size first, then `COLUMNS` fallback, default 100 (trap 2). |
| Terminal detection (`TTY_COMPATIBLE`, `FORCE_COLOR`, `isatty`)                                            | `anstream::AutoStream` (`ColorChoice::Auto`) or `anstream::ColorChoice::global()`; do not hand-roll `isatty`.                                                                                                                                                             |
| Color env (`NO_COLOR`, `FORCE_COLOR`, `COLORTERM`, `TERM`)                                                | `anstream` policy (`NO_COLOR` > `CLICOLOR_FORCE` > `CLICOLOR=0` > TTY && (`TERM` set and not `dumb`, or `CLICOLOR`, or `CI`)); rich's `FORCE_COLOR`/`TTY_COMPATIBLE` and `COLORTERM` truecolor rules are not replicated unless the owner requires them (trap 1).          |
| Markup parsing                                                                                            | None. All product strings are plain text; `[required]`, `[default: ...]` and user-supplied messages are literal. Do not enable any markup parser on dynamic text.                                                                                                         |
| `presentation._width` (East Asian F/W = 2)                                                                | `unicode-width` 0.2.3 (`UnicodeWidthStr::width` / `UnicodeWidthChar::width`). F/W and ambiguous widths match; combining marks and control characters differ (trap 5).                                                                                                     |
| Version output                                                                                            | `Command::version` prints `name version` by default; recorded `version.stdout` is the bare `8.0.11`. Use a custom `--version` handler or `disable_version_flag` + explicit arg, and take the value from the runtime identity (`VERSION`), not `CARGO_PKG_VERSION` alone.  |
| Error rendering                                                                                           | clap errors carry `ErrorKind`/`ContextKind`; the product maps them to `outcome.Failure` and renders the plain `Action required` page (or JSON) with exit 2. `--json` detection stays on raw argv as in the original.                                                      |
| Exit codes and streams                                                                                    | Help/version 0 on stdout; parse errors 2 on stderr; doctor failure 1 with page on stdout; product failure 2 on stderr; success 0 on stdout; `pending_handoff_wait` line on stderr with flush only when not `--json`.                                                      |

## Semantic traps

1. **TTY vs pipe detection and color env precedence.** The three engines disagree.
   rich: `TTY_COMPATIBLE` override, then `FORCE_COLOR` (present non-empty = on, empty =
   off), else `isatty`; `NO_COLOR` only strips color from segments; no `CLICOLOR` or
   `CLICOLOR_FORCE`. anstream: `NO_COLOR` non-empty = Never, else `CLICOLOR_FORCE`
   non-empty = Always, else `CLICOLOR=0` = Never, else TTY and (`TERM` set and not
   `dumb`, or `CLICOLOR` enabled, or `CI` present) = Always; `FORCE_COLOR` is ignored.
   `console`: `NO_COLOR` present with any value (including empty) disables; `CLICOLOR`/
   `CLICOLOR_FORCE` separate. `supports-color` (owo-colors): `FORCE_COLOR` first. The
   recorded runner sets no `TERM`, but a host or CI environment may leak `CI`, `TERM`,
   `NO_COLOR`, or `CLICOLOR*`; a piped run must still emit no ANSI. Pick anstream's
   policy, document it, and test the matrix rather than assuming rich's rules.
2. **Width detection from `COLUMNS` and terminal size.** rich prefers `COLUMNS` over
   `os.get_terminal_size`, probes stdin/stdout/stderr, and defaults to 80; dumb terminals
   are 80x25. clap with `wrap_help` prefers `terminal_size::terminal_size()` and falls
   back to `COLUMNS`/`LINES` only when no TTY, defaulting to 100; without `wrap_help`
   wrapping is a no-op and width is 100. `terminal_size` probes stdout, stderr, stdin in
   that order. `console::Term::size` and `comfy-table` ignore `COLUMNS`. The recorded
   cases run with `COLUMNS=80` and no TTY, so the Rust help must render at 80 columns
   there; clap's `wrap_help` does fall back to `COLUMNS` when `terminal_size()` returns
   `None`, but a real PTY with a different size would not honor `COLUMNS` the way rich
   does. If recorded help bytes must match, a small resolver plus the rich-compatible
   renderer is needed; otherwise this is a recorded, intentional help-layout change.
3. **Markup parsing vs plain text.** rich's `Console` defaults to `markup=True`, but
   Cyclopts passes `Text` and the product's pages use plain `print()`. Bracketed text
   such as `[required]`, `[default: 8792]`, `[red]` inside a user path or error message
   is literal in the original. Neither clap nor anstream parses markup (anstream only
   strips ANSI escape sequences when color is off). Never pass dynamic strings through
   a markup parser; if styled output is ever added, build `anstyle` values around the
   plain string, not `[style]` tags.
4. **stdout vs stderr and exit codes.** Help, version, success pages and success JSON go
   to stdout; parse errors (exit 2), product failures (exit 2), failure JSON, and the
   recovery wait line go to stderr; `doctor` failure is exit 1 with its page on stdout
   and empty stderr; no-args prints help to stdout and exits 0. clap's
   `Error::exit_code()` gives 2 for parse errors and 0 for `DisplayHelp`/
   `DisplayVersion`, matching the split, but the product's own error page must stay
   plain and must not gain clap's `error:` prefix or ANSI codes when piped.
5. **Display width differences.** `unicode-width` 0.2.3 matches Python's
   `east_asian_width` for F/W (2) and ambiguous (1), but returns 0 for combining marks
   where Python returns 1, and differs on control characters. Product labels are ASCII;
   values may contain paths or messages with combining characters. Keep the width
   function in one place and cover non-ASCII values with a test.
6. **Windows/ANSI behavior.** Targets are `linux-x86_64` and `macos-arm64` only
   (`product_identity.RELEASE_PLATFORMS`). Both are Unix terminals; ANSI output and
   `terminal_size`'s ioctl path apply. `anstream`'s default `wincon` feature and
   clap's Windows console handling are inert here; do not add a Windows code path or
   test matrix. Rich's `is_dumb_terminal` (`TERM` `dumb`/`unknown`) has no direct
   anstream equivalent: anstream treats `TERM=dumb` as no color but still detects width
   via `terminal_size`/`COLUMNS`, while rich forces 80x25. Record whichever behavior the
   Rust product adopts.
7. **Compatibility boundary.** ADR-004 allows human-facing CLI text (help, error
   wording) to change, while the spec requires recorded app cases to replay at 100%
   and ADR-004 keeps error bodies compared by status unless wording is contract. The
   recorded help fixtures are human-facing text captured with `COLUMNS=80` and no TTY,
   with no ANSI; if replay compares them byte-for-byte, the rich panel layout, the
   bare version string, the `*` column and the exact wrapping become de facto
   requirements. Decide explicitly: either reproduce the rich help layout (custom
   renderer over clap metadata) or record the help layout change in
   `rust/DECISIONS.md` and re-record those cases.

## What still needs a recorded case or test to prove

- Help bytes at `COLUMNS=80` with no TTY for `help`, `help-short`, no-args, and
  `install --help` (asterisk column, 25-wide name column, description at column 30).
- Width precedence with a real PTY: terminal size vs `COLUMNS` (rich: `COLUMNS` wins;
  clap `wrap_help`: terminal size wins), and the default width with neither set (rich
  80, clap 100).
- Color matrix on a pipe and on a PTY: `NO_COLOR` (empty and non-empty),
  `CLICOLOR_FORCE`, `CLICOLOR=0`, `FORCE_COLOR`, `TERM=dumb`, `TERM` unset, `CI=1`,
  `COLORTERM=truecolor`; assert no ESC bytes whenever output is piped.
- Parse error to product `Action required` page on stderr, exit 2, with `--json` and
  without, including `--json` appearing after an invalid option.
- `version` output (bare version value, not `name version`) and its source (`VERSION`
  file / runtime identity vs `CARGO_PKG_VERSION`).
- `doctor` failure: exit 1, page on stdout, empty stderr; `pending_handoff_wait`:
  stderr with flush, suppressed under `--json`.
- Non-ASCII and combining-character values in product page labels and help
  descriptions, compared against `presentation._width`.
- A test that `TERM=dumb` and no `COLUMNS` produce the documented width and color
  behavior, whichever policy is adopted.
