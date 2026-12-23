---
type: Plan
title: "Shared bucket lookup that keeps error causes"
description: "One private lookup by bucket ID for the three read-before-update paths, with underlying errors kept as sources."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Shared bucket lookup that keeps error causes

Closes #347.

Three places read a bucket by ID before changing it. Each has its own copy of the lookup, and two of
them discard the error that explains why the read failed. `BucketsClient::update` already documents
that the unreadable error keeps the original error as its source, so this is a bug against the docs.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Lookup | One `pub(super)` async method on `BucketsClient` in `src/buckets/mod.rs`, next to `get`: `find_by_id(&self, id: &BucketId) -> Result<Option<Bucket>, Error>`. It sends the existing private `ListBody` with `bucket_id: Some(id)`, so no ID is cloned | Calling `list(&BucketFilter { .. })`, which owns its ID and forces a clone; a new module |
| Error mapping | Callers keep their own kind and message. The helper returns the raw error or `None`; each caller adds its unreadable error with `.with_source(..)` | A shared mapper with kind and message parameters |
| Missing bucket | Still the caller's unreadable error, with no source, because nothing failed underneath | Inventing a not-found source |
| Retention decoding | Filter the borrowed JSON on non-null `mode` and `period.unit`, then deserialize `DefaultRetention` from the `&Value` once | A second set of raw structs with optional fields, which would reject input accepted today |

## Out of scope

- Public signatures, error kinds, error messages and retry classification.
- Revision pinning in `prepare_file_lock` and `merge_replication`.
- `list`, `get` and `create`, including the repeated list requests inside `list`.
- Serde's own message as a source. It can echo response content. Attach the crate's typed error only.

## Files that change

- `src/buckets/mod.rs`: add `find_by_id`. Touch nothing else here; another branch edits this file's docs.
- `src/buckets/default_lock.rs`: use the lookup, keep the parse error as source, decode once, remove
  the two outdated `issue #49` notes.
- `src/buckets/replication.rs`: use the lookup in `merge_replication`.
- `src/buckets/replication_helper.rs`: `read` uses the lookup and keeps the list error as source.
- `tests/buckets_default_lock.rs`, `tests/buckets_replication_helper.rs`: new assertions.
- `.changes/unreleased/`: one `Fixed` entry.

## Task breakdown

### T1: failing tests for the lost causes
files: `tests/buckets_default_lock.rs`, `tests/buckets_replication_helper.rs`; depends: independent
- Enabling Object Lock on a bucket whose visible lock settings are malformed (`isFileLockEnabled`
  missing or not a boolean) returns `ObjectLockUnreadable`, its `source()` downcasts to
  `backblaze::Error` with kind `Serialization`, and no `b2_update_bucket` call is sent.
- A failed list call in `setup_replication` and in `replication_status` returns
  `ReplicationUnreadable` whose `source()` downcasts to `backblaze::Error` with the service status
  and B2 code, and no update is sent.
- verify: run both test files → the new assertions fail because `source()` is `None`.

### T2: shared lookup and kept causes
files: `src/buckets/{mod,default_lock,replication,replication_helper}.rs`; depends: T1
- Add `find_by_id`, call `capture_identity` on the returned buckets as `list` does, and keep the
  exact-ID match on the response.
- Replace the three copies. Attach the list error and the lock parse error as sources.
- verify: T1 tests pass; all existing tests in the `buckets_*` files pass unchanged.

### T3: decode default retention once
files: `src/buckets/default_lock.rs`; depends: T2
- Replace the `has_mode`/`has_unit`/`from_value(cloned)` block with one filtered decode. Indexing a
  borrowed `Value` with a string key returns null for a missing key or a non-object.
- This is a refactor. Before editing, add characterization cases to the existing parse test:
  `defaultRetention` absent, `period` null with a mode set, `mode` null with a malformed period (all
  mean no default), and a mode and unit with a non-numeric duration (serialization error).
- verify: the characterization cases pass before and after the change.

### T4: docs and changelog
files: `src/buckets/default_lock.rs`, `.changes/unreleased/`; depends: T2
- The module docs and `RetentionUpdate::Clear` say the clearing form needs live confirmation. It was
  confirmed and #49 is closed: sending `{"mode":null}` clears the default and Object Lock stays
  enabled. State that and drop the issue references.
- Changelog: "Bucket update and replication setup errors now keep the underlying read or parse error
  as their source."
- verify: `git grep -n "issue #49" src` → no output; `make changelog-check` → passes.

## Waves

Wave 1: T1. Wave 2: T2. Wave 3: T3 and T4, both in `default_lock.rs`, one after the other.

## Gotchas

- `find_by_id` is used only by data-plane modules. Gate it with
  `#[cfg(feature = "unstable-data-plane")]` or the build without that feature fails on dead code.
- `replication_helper::config` returns the typed parse error directly today. Leave that as is.
- `tests/buckets_default_lock.rs` reads `src/buckets/mod.rs` as text and splits on
  `/// Updates a bucket`. Keep that marker unique.

## Bottom line

`make verify` passes. `cargo clippy --lib --no-default-features --features reqwest-backend -- -D warnings`
passes. `git grep -n "bucket_id: Some(id.clone())" src/buckets` returns nothing. The public API is
unchanged.
