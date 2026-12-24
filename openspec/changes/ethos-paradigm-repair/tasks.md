# Tasks

## 1. Decision records

- [x] 1.1 Reorder DR-0001 front matter, move its date into `date:`, remove the body date line, and add the DR-0001 row to the decisions index; verify ETHOS reports no decision-record gaps

## 2. CI projection

- [x] 2.1 Add `.config/checks/ci-projection/policy.toml`, `.config/ci/pipeline.cue`, `.config/ci/parameters.toml`, `.config/ci/verification.cue`, and `.config/ci/runners.toml`; generate `.github/workflows/ci.yml` through `ethos lane project` and verify `ethos lane project --check` passes

## 3. Record and delivery

- [x] 3.1 Add the `CHANGELOG.md` entry and verify `ethos lane format --check --json` passes
