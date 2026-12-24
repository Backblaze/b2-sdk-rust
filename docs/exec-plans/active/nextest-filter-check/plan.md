---
type: Plan
title: "Fail CI when a nextest override matches no test"
description: "Check that every filter in the nextest configuration still selects at least one test."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Fail CI when a nextest override matches no test

Closes #354.

`.config/nextest.toml` gives one decoder test a 5 second limit in the `mutations` profile. The filter
names the test exactly. If the test is renamed, nextest accepts the filter, matches nothing, and the
limit silently stops applying, so mutation runs can hang until the 600 second limit.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Source of filters | Read them from `.config/nextest.toml` with `tomllib` | A test that repeats the current filter, which misses new ones |
| How a match is counted | Count test cases with `filter-match.status == "matches"` in `cargo nextest list --message-format json` | The exit code or `test-count`: with nextest 0.9.152 an unmatched filter exits 0 and still reports the full count |
| Where it runs | Linux only, after `make verify` in the `verify-platforms` job, which is required and has already built the tests | `mutations.yml`, which is not a required check; a new job that builds everything again |
| Installing nextest | The pinned 0.9.152 archive with the checksum already in `mutations.yml` | `cargo install`, which compiles it on every run; a new third-party action |

## Out of scope

- The filter, the limits and the mutation workflow's behavior.
- Running the test suite with nextest.

## Files that change

- `scripts/check-nextest-filters.py` (new) and `scripts/tests/test_nextest_filters.py` (new).
- `.github/workflows/ci.yml`: two Linux-only steps in `verify-platforms`.

No changelog entry: nothing under `src/` or `Cargo.toml` changes.

## Task breakdown

### T1: The check

files: `scripts/check-nextest-filters.py`, `scripts/tests/test_nextest_filters.py`; depends: none

- Red: write the tests first, with a fake `cargo` on `PATH` that prints chosen JSON. Cases: a filter
  that matches one test passes; one that matches none fails and the message names the profile and the
  filter; two filters where only the second matches none also fails; a failing `cargo` fails the check
  and shows its error output; an override without a `filter` is skipped; unreadable JSON fails.
- Green: for each profile, take `default-filter` and every override `filter`. Run
  `cargo nextest list --locked --all-features --profile <profile> -E <filter> --message-format json`
  as an argument list, not through a shell. Count matching test cases over all `rust-suites`. Report
  every filter that matches none, then exit 1.
- Fail if the configuration holds no filter at all, so an emptied or moved file is noticed.
- verify: `python3 -m unittest scripts/tests/test_nextest_filters.py` fails, then passes.

### T2: Run it in CI

files: `.github/workflows/ci.yml`, `scripts/tests/test_nextest_filters.py`; depends: T1

- After `make verify`, with `if: ${{ runner.os == 'Linux' }}`: download the archive into
  `$RUNNER_TEMP`, check its SHA-256, extract `cargo-nextest`, add it to `GITHUB_PATH`. Then run the
  script in the next step. Copy the URL form and curl flags from `mutations.yml`.
- Add a test that reads both workflows and fails if their nextest version or Linux checksum differ.
- verify: `make review-test` passes and `zizmor --persona pedantic .github/workflows/` reports
  nothing new.

### T3: Prove it catches a rename

files: none committed; depends: T1

- With nextest 0.9.152 installed, run the script: it passes. Rename
  `decoder_finishes_each_kind_of_input_byte` in `src/codec.rs` or its test file, run it again and
  record the failure, then restore the name.
- verify: both outputs are in the PR and `git status` is clean afterward.

## Waves

1. T1.
2. T2 and T3.

## Gotchas

- The Windows branch of `make verify` does not run `scripts/tests`, and macOS has no nextest. The
  unit tests must not need the real tool.
- `GITHUB_PATH` takes effect in the next step, not the current one.
- `cargo nextest list` builds test binaries. Use the same features as `make verify` (`--all-features`)
  so it reuses that build.
- `tomllib` needs Python 3.11, which the repository's script tests already require.

## Bottom line

`make verify` passes locally, the script passes on the real configuration, and the T3 output shows it
failing on a renamed test. The Linux `verify` job shows the new step running and passing; that part
can be confirmed only in the PR's CI run.
