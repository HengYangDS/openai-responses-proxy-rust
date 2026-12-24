# Design

## Context

The rewrite inherited an encoding of tagged values (`$object`, `$utf16`, `$codepoints`, `$bytes`, `$int`, `$dict`) and the Python-derived rules for float formatting, JSON decoding, type names, and equality. Comments currently say things like "Python's `repr(float)`" or "Python `json.loads`" instead of stating the rule the code implements.

## Goals / Non-Goals

**Goals:**

- Every active source comment and current document describes the behavior in the product's own terms.

**Non-Goals:**

- Changing any behavior, marker name, error text, or public contract.
- Editing archived OpenSpec Changes, which are immutable history.

## Decisions

- Replace "Python X" with the rule itself: for example "shortest round-trip float digits with a decimal point or exponent" instead of "Python's `repr(float)`"; "the `$utf16` marker carries UTF-16 code units" instead of "a Python str".
- Keep every boundary note (for example the Unicode category difference in `is_word` and the `Other_Alphabetic` remark) because it explains a deliberate behavior choice.
- In `README.md`, state the standalone Rust product and its boundaries without naming another runtime; in `dr-0001`, describe the earlier product generically where the history needs it.

## Risks / Trade-offs

Rewording can drop a subtle rule; each rewritten comment keeps the concrete rule and the full test suite and layout gate run after.
