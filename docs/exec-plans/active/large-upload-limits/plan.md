---
type: Plan
title: "Name large-upload limits and type the request bodies"
description: "Replace repeated literals with constants, hand-built JSON with structs, and an optional task set with a plain one."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Name large-upload limits and type the request bodies

Closes #352.

`src/files/large_upload.rs` repeats B2's limits as bare numbers, builds each request body with
`json!`, and stores its upload tasks as `Option<JoinSet>` although an empty `JoinSet` means the same
thing. A changed limit or a mistyped field name would not be caught by the compiler.

This is an internal refactor. Requests, errors, limits and public API stay the same.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Part limit | `pub(super) const MAX_LARGE_FILE_PARTS: u16 = 10_000`, shared with `compose.rs` and `copy.rs` | One copy per file |
| Size limit | Reuse the existing `LARGE_FILE_LIMIT_BYTES` in `compose.rs` | A second constant |
| Time limits | `CLEANUP_TIMEOUT` for cleanup and a separate constant for the start-cancel grace period, both 30 s | One constant for two unrelated waits |
| Request bodies | Private `Serialize` structs and one small encode helper | `json!`, or public request types |
| Field order | Declare fields in alphabetical wire-name order so the bytes match today's `json!` output | Reordering bodies in a refactor |
| Upload tasks | `JoinSet` held directly; `std::mem::take` in `Drop` | `Option<JoinSet>` with `expect` |

## Out of scope

- Request bodies in `copy.rs` and `compose.rs`; only their limit literals change.
- The simulator's own `MAX_PARTS`, which checks the client independently.
- Upload concurrency, retry, resume and cancellation behavior.

## Files that change

- `src/files/large_upload.rs`, `compose.rs`, `copy.rs`, and unit tests beside them.
- `.changes/unreleased/`: one `Changed` entry that states an internal cleanup with no behavior
  change, because `make changelog-check` requires an entry for `src/` changes.

## Task breakdown

### T1: Pin the request bodies

files: `src/files/large_upload.rs` tests; depends: none

- Before changing production code, add tests that compare exact request bytes with string literals:
  start (plain; with retention and legal hold; with SSE-B2; with SSE-C using a dummy key), finish,
  list parts, list unfinished with and without `startFileId` and `namePrefix`, and cancel.
- These are characterization tests and pass immediately; say so in the PR.
- verify: they pass on the unchanged code.

### T2: Name the limits

files: `large_upload.rs`, `compose.rs`, `copy.rs`; depends: T1

- Replace each `10_000` that means parts, the repeated size limit, the 30 s waits, and the page
  sizes: default 100, parts 1 to 1000, unfinished files 1 to 100, and the internal requests of 1000
  and 100.
- Where an error message contains a limit, keep the exact text.
- verify: `grep -nE '10_000|from_secs\(30\)' src/files/{large_upload,compose,copy}.rs` shows
  only constant definitions.

### T3: Type the request bodies

files: `large_upload.rs`; depends: T1

- Add borrowed structs with `#[serde(rename_all = "camelCase")]`, and `skip_serializing_if` where the
  key is absent today. The file-ID body is used by several calls: define it once.
- Do not derive `Debug` on the struct that carries SSE-C key fields.
- A failed encode returns the crate's `Serialization` error.
- verify: the T1 literals pass unchanged and `grep -n 'json!' src/files/large_upload.rs` finds no
  request body.

### T4: Hold the task set directly

files: `large_upload.rs`; depends: T1

- `CancelOnDrop.tasks` becomes a `JoinSet`. Create it with `JoinSet::new()`, including where the
  field is `None` today, and use `&mut guard.tasks` at the call sites.
- In `Drop`, take the set and keep the order: abort all, drain, then cancel the large file in the
  background.
- Confirm a test covers dropping an upload mid-part: no part runs after the drop, and one cancel
  request is sent. Add it before the change if it is missing.
- verify: no `expect` remains on `tasks`; `cargo test --locked --all-features large_upload` passes.

## Waves

1. T1.
2. T2, T3 and T4, one after another, since they share a file.

## Gotchas

- `serde_json` here has no `preserve_order`, so `json!` sorts keys. A struct keeps declaration order.
  That is why the fields must be declared alphabetically by wire name, at every nesting level.
- `Drop` must not start a background cancel when there is no large file to cancel or no runtime. Keep
  the existing conditions.
- `u16` for the part limit needs conversions at some `usize` and `u64` call sites. Use `usize::from`
  or `u64::from`, not `as`.

## Bottom line

`make verify`, `cargo test --locked --no-default-features --features reqwest-backend --all-targets`
and `make changelog-check` pass, with output in the PR. The T1 byte literals are identical in the
first and last commit.
