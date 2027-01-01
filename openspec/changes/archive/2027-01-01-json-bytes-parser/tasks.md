# Tasks

- [x] 1.1 Generalize the JSON parser cursor over UTF-8 `&str` and decoded `&[char]`, and add `parse_json_bytes` and `parse_json_bytes_bounded` with the existing encoding detection and budget.
- [x] 1.2 Route product callers to the byte entry points and keep the slice entry points for the fallback and tests.
- [x] 1.3 Add tests for UTF-8 BOM, UTF-16/32 inputs, invalid UTF-8, lone surrogates, budget rejection and parity with the old path.
- [x] 1.4 Verify workspace tests, clippy, formatting and documentation.
