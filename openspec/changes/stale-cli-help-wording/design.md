# Design

## Context

DR-0004 removed the serving handoff protocol, and `reload` now restarts the supervised runtime or starts it when stopped. The CLI reference already describes that behavior (the install guide states the restart); the boxed help text in `rust/crates/cli/src/cli/help.rs` was not updated and still says "Hand off the installed service". The CLI reference's `rollback` row also describes only a retained predecessor, while the command and its help accept any explicit installed or retained release through `--to-release`.

## Goals / Non-Goals

**Goals:**

- The root and `reload` command help describe the current reload behavior.
- The CLI reference and the help agree on the `rollback` wording.
- The fixed-width help box stays aligned.

**Non-Goals:**

- Changing any command behavior or option.
- Editing historical decision records.

## Decisions

**Wording.** Use the existing `docs/reference/cli.md` sentence for `reload` and the existing help sentence for `rollback`, so the two documents say the same thing in both directions.

**Box layout.** Keep the help box width unchanged and adjust the trailing padding on the shortened `reload` line.

## Risks / Trade-offs

- The help text is asserted only through command-name tests; the 80-column alignment was checked by measuring every bordered help line, not by an automated layout check.
