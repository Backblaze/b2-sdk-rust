---
type: Plan
title: "Simplify parallel download state and bound hashing per poll"
description: "Replace three linked options with one enum, share the attempt limit, and hash large chunks in slices."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Simplify parallel download state and bound hashing per poll

Closes #351.

`ParallelDownload` (`src/files/parallel.rs`) tracks the end of a download in three fields,
`progress`, `progress_finish` and `progress_terminal`, the last an `Option<Option<Result<..>>>`. Two
`expect` calls rely on them agreeing. The attempt limit `20` is written separately in this file and
in `src/files/download.rs`. `poll_unmetered` also hashes a whole chunk in one poll, which holds the
executor thread. Measured with the crate's SHA-1 in release mode on an M5 Pro:

| Chunk | Time in one poll |
|---|---|
| 1 MiB | 0.75 ms |
| 10 MiB | 7.5 ms |
| 100 MiB | 74 ms |

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Finishing state | One private enum: no callback, reporting with its guard, finishing with the saved item and future | Keeping linked options and the `expect` calls |
| Attempt limit | One `DOWNLOAD_ATTEMPT_BUDGET: u32 = 20` in `download.rs`, used by both files | Tying it to the `RetryPolicy` default, which is a separate setting |
| Hashing | At most 1 MiB per poll, then wake and return `Pending` | `spawn_blocking`, which adds a runtime requirement and a copy of the state; leaving 74 ms polls |
| Invalid options | Document that setters accept any value and `parallel_download` returns `InvalidConfig` before any request | Setters that return `Result` or panic |

## Out of scope

- Public signatures, chunk scheduling, checksum rules and retry behavior.
- Hashing in the sequential reader or in uploads.
- The non-hashing `expect` calls in `schedule` and `parallel_download_inner`.

## Files that change

- `src/files/parallel.rs`, `src/files/download.rs`.
- `src/files/large_parallel_download_tests.rs`, and `tests/large_parallel_download.rs` only if a
  case fits there better.
- `.changes/unreleased/`: one `Fixed` entry.

## Task breakdown

### T1: Bound hashing per poll

files: `src/files/parallel.rs`, its tests; depends: none

- Red: with one ready chunk of 2.5 MiB, poll by hand with a counting waker. Expect `Pending`,
  `Pending`, then the chunk, with one wake for each `Pending`. Today the first poll returns the chunk.
- Green: keep the front chunk in `ready` and record how many of its bytes are hashed. Each poll
  hashes up to 1 MiB. If bytes remain, call `wake_by_ref` and return `Pending`. Remove the chunk from
  `ready` and advance `next_to_emit` only when it is fully hashed, so it still counts toward the
  concurrency bound.
- Also test: a chunk of exactly 1 MiB returns in one poll; a 2.5 MiB final chunk with a wrong
  checksum returns the mismatch instead of the chunk; a correct one ends `Verified`.
- verify: the first test fails, then `cargo test --locked --all-features --lib parallel` passes.

### T2: One finishing state

files: `src/files/parallel.rs`; depends: T1

- This is a refactor. First confirm tests cover: progress finishes before the end of the stream,
  before a returned error, and only once; polling again after the end returns `None`; dropping the
  stream while the finish future is pending does not hang. Add any that are missing.
- Replace the three fields with the enum. `finished` stays, since it stops chunk work, not progress.
- Take the saved item with `std::mem::replace` or `take`, so no `expect` is needed in
  `poll_terminal`.
- verify: the same tests pass, and neither `progress finish exists` nor `terminal exists` remains.

### T3: Share the attempt limit

files: `src/files/download.rs`, `src/files/parallel.rs`; depends: T2

- Add the constant as `pub(super)`. Replace the literal `20` where it means attempts: in
  `download.rs` the default `attempt_budget`, the check in the resume loop, `max_attempts`, the
  `download_with_retry` call and the `HEAD` call; in `parallel.rs` the check, the `attempt_budget`
  call and both retry guards.
- Do not touch the `"%20"` strings.
- verify: `grep -nE '\b20\b' src/files/parallel.rs src/files/download.rs` shows only the constant
  and `%20`.

### T4: Document validation

files: `src/files/parallel.rs`, `.changes/unreleased/`; depends: none

- `with_chunk_size`: valid from 1 to `isize::MAX`. `with_concurrency`: valid from 1 to 32. Both do
  not check the value. `parallel_download` returns `ErrorKind::InvalidConfig` before sending a
  request. State the same on `parallel_download`.
- Changelog, `Fixed`: parallel downloads hash large chunks in slices so they do not hold the
  executor thread.
- verify: `make doc` and `make changelog-check` pass.

## Waves

1. T1 and T4.
2. T2.
3. T3.

## Gotchas

- Returning `Pending` without a wake hangs the download.
- `finish_verification` must run only after the last byte of the last chunk is hashed.
- `poll_unmetered` can return `Pending` while a chunk is being hashed. Progress must not count that
  chunk until it is returned.
- An error that arrives from a later chunk is still reported only when the stream reaches the point
  where it polls `in_flight`, as today.

## Bottom line

`make verify` and
`cargo test --locked --no-default-features --features reqwest-backend --all-targets` pass, with
output in the PR. The PR includes the T1 failing output and the public API is unchanged
(`make semver-check` reports nothing new for `files::parallel`).
