---
type: Plan
title: "Separate bucket request types from the wire format"
description: "Give bucket create and update private request bodies, typed public fields and builders that cannot fail."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Separate bucket request types from the wire format

Closes #355.

`BucketCreate` and `BucketUpdate` (`src/buckets/mod.rs`) are both the public parameters and the JSON
body. Their CORS, lifecycle and replication fields are raw `serde_json::Value`, so a typed rule is
encoded to JSON by a builder, parsed back to a rule by the validator, and encoded again when sent.
Because of the first step, six builders return a `Result` that callers must handle although their
input is already typed.

After this change the public types hold typed rules, two private structs own the JSON, and the
builders return `Self`. The JSON sent to B2 does not change.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Wire format owner | Private `CreateRequest` and `UpdateRequest` in `src/buckets/mod.rs`, built from the public types | Keeping public `Serialize`, which makes every wire detail public API |
| Rule fields | `Option<Vec<CorsRule>>`, `Option<LifecycleRules>`, `Option<ReplicationConfiguration>` | Raw `Value` fields beside typed ones: two ways to set one thing |
| Fields this crate does not model | Keep them: `CorsRule` and `LifecycleRule` already do; add a private flattened map to the four replication types | Dropping them, which would erase service settings on a read, edit, update cycle |
| Builders | `with_cors_rules`, `with_lifecycle_rules` and `with_replication_configuration` return `Self` | Keeping `Result` for errors that belong to sending |
| When invalid rules fail | In `create` and `update`, before any request, with the current error kinds and messages | Validation in the builders |
| `BucketCreate` | `#[non_exhaustive]`, like `BucketUpdate` | Leaving it open, so each new field breaks callers |
| Feature gating | `cors_rules`, `lifecycle_rules`, `replication_configuration` and `file_lock_enabled` need `unstable-data-plane` on both types; `default_server_side_encryption` needs no feature on either | The present mix, where the same field is gated on one type only |
| SDK-made edits (`merge_replication`, `prepare_file_lock`) | Edit the private `UpdateRequest` | Editing the caller's `BucketUpdate` |
| Paired replication helper | Keeps its raw JSON sides and sends through a crate-internal `update_request` shared with `update` | Rewriting the helper |

## Out of scope

- New bucket settings, a stricter rule validator, or any change to response types.
- `src/buckets/cors.rs`, `lifecycle.rs` and `replication.rs` read methods (`typed_*`).
- The Cargo version. Do not bump it. The `api compatibility` check reports the intended breaks and is
  not a required check; list what it reports in the PR.

## Files that change

- `src/buckets/mod.rs`, `cors.rs`, `lifecycle.rs`, `replication.rs`, `replication_helper.rs`,
  `default_lock.rs`, and their unit tests.
- Integration tests: `tests/buckets_cors.rs`, `buckets_lifecycle.rs`, `buckets_replication_config.rs`,
  `buckets_replication_helper.rs`, `buckets_default_lock.rs`, `enc_sse_b2.rs`, `files_upload.rs`,
  `standalone_simulator.rs`, `live_b2.rs`.
- Docs: `docs/public-api-conventions.md`, `docs/upgrading.md`, `docs/usage-guide.md`, and the
  bucket-crud, bucket-cors, bucket-lifecycle, bucket-replication-config and bucket-default-lock specs
  under `docs/product-specs/features/`.
- `.changes/unreleased/`: one `Changed` entry.

## Task breakdown

### T1: Pin the current JSON

files: `src/buckets/tests.rs`; depends: none

- Before changing production code, add tests that capture the body sent by `create` and `update`
  through the test transport, comparing whole JSON values with literals. Cover: default create sends
  `allPrivate`; `file_lock_enabled: Some(false)` is omitted; empty CORS and lifecycle lists are sent
  as `[]`; an explicit `null` lifecycle day survives; retention `Keep` is omitted, `Set` sends the
  value and `Clear` sends `{"mode":null}`; `ifRevisionIs`; both replication sides.
- Check each literal against the request field tables in B2's
  [b2_create_bucket](https://www.backblaze.com/apidocs/b2-create-bucket) and
  [b2_update_bucket](https://www.backblaze.com/apidocs/b2-update-bucket) docs, not only against current
  output. Report any difference instead of changing behavior. State in a comment that these tests do
  not show that the service accepts the body.
- These are characterization tests. They pass immediately; say so in the PR.
- verify: `cargo test --locked --all-features --lib buckets::` passes on the unchanged code.

### T2: Keep unknown replication fields

files: `src/buckets/replication.rs`, `replication_tests.rs`; depends: none

- Red: parse a configuration with an unmodeled field at each of the four levels, encode it, and
  expect every field to survive.
- Green: add a private `#[serde(flatten)] unknown_fields: BTreeMap<String, serde_json::Value>` to
  `ReplicationConfiguration`, `ReplicationSource`, `ReplicationDestination` and `ReplicationRule`.
  Constructors set it empty. Follow the pattern in `LifecycleRule`.
- verify: the new test fails first, then `cargo test --locked --all-features replication` passes.

### T3: Private request bodies and typed fields

files: `src/buckets/*.rs`; depends: T1, T2

- Red: write one test per builder that chains without `?` or `unwrap`, and tests that an invalid
  rule set through a field, not a builder, fails in both `create` and `update` with zero requests.
- Red: add trybuild cases under `tests/ui/`, following `upload_url_serialize.rs`, that pass
  `BucketCreate`, `BucketUpdate` and `RetentionUpdate` to `serde_json::to_value`. Each must fail to
  compile because `Serialize` is missing. They compile today, which is the red result.
- Add `CreateRequest` and `UpdateRequest` with the serde attributes now on the public types. They
  replace the `create` and `update` references flattened into `CreateBody` and `UpdateBody`. Their
  lifecycle, CORS and replication fields stay raw JSON because `merge_replication` works on raw
  values.
- Convert public to private with one fallible function per type. A failed encode returns the
  existing `Serialization` error. `LifecycleRules::encode` stays the only lifecycle encoder, since it
  restores explicit `null` days.
- `create` and `update` validate, then convert, then send. Apply the `allPrivate` default to
  `CreateRequest`.
- CORS and lifecycle validators take typed rules, so the parse step disappears. Replication
  validation stays on the raw value inside `update_request`, because the paired helper uses it too.
- Remove `Serialize` from `BucketCreate`, `BucketUpdate` and `RetentionUpdate`. Encode retention with
  `serialize_with` on the private field.
- Mark `BucketCreate` `#[non_exhaustive]`. Replace its "Build with `..Default::default()`" text with
  an example that assigns fields, and add the same `compile_fail` doctest that `BucketUpdate` has.
- verify: T1 tests pass with their JSON literals unchanged. The only allowed edit to them is how the
  input is built.

### T4: Move callers, tests and docs

files: the integration tests and docs listed above; depends: T3

- Replace raw JSON inputs with typed rules. Where a test needs JSON the constructors cannot make,
  use `serde_json::from_value::<ReplicationConfiguration>(raw)` or the equivalent rule type, with all
  six replication rule fields present.
- Update the rustdoc: the examples at the top of `src/buckets/cors.rs` and `src/buckets/lifecycle.rs`
  call `.unwrap()` on the builders, the example in `default_lock.rs` builds a `BucketCreate` literal,
  and field docs in `mod.rs` say "untyped".
- Tests that called `serde_json::to_value` on a public request type now assert on the request the
  transport received.
- Delete a raw-JSON test only when the type system makes its input impossible, and name each one in
  the PR.
- `docs/public-api-conventions.md`: replace the lines that say the helpers keep
  `Result<Self, Error>`. `docs/product-specs/features/bucket-cors/spec.md`: remove the line that says raw fields remain.
- Gate the tests that use a newly gated field.
- verify: both feature-reduced commands in the bottom line pass.

### T5: Changelog and migration notes

files: `.changes/unreleased/`, `docs/upgrading.md`; depends: T3

- One `Changed` entry starting `**Breaking:**`. List each break with what to do: remove `?` or
  `.unwrap()` after the three builders; pass typed rules, or parse existing JSON with
  `serde_json::from_value`; build `BucketCreate` with `default()` and field assignment; stop
  serializing `BucketCreate`, `BucketUpdate` and `RetentionUpdate`, and keep your own serializable
  type if you store settings (`DefaultRetention` can still be serialized); enable `unstable-data-plane` (on by default) for the gated fields.
- Warn about parsed replication rules: `serde_json::from_value` reads a missing `isEnabled` as `false`
  and a missing `priority` as `0`, and both are then sent. Tell callers to include both fields, or to
  use `ReplicationRule::new`, which sets `true` and `128`.
- Put a before and after example for each in `docs/upgrading.md`.
- verify: `make changelog-check` passes.

## Waves

1. T1 and T2.
2. T3.
3. T4 and T5.

## Gotchas

- `tests/buckets_default_lock.rs` (near line 525) reads `src/buckets/mod.rs` as text and splits on
  `pub struct BucketUpdate`, `pub file_lock_enabled`, `/// Updates a bucket` and
  `pub async fn update`. It also requires the `BucketUpdate` migration line in `CHANGELOG.md`. Keep
  those anchors and the assertions valid; do not weaken the test.
- A partial replication update reads the bucket and pins its revision. The caller's explicit
  `if_revision_is` still wins.
- `file_lock_enabled: Some(true)` on a bucket that already has the lock is dropped from the body.
- Unknown replication fields inside the side the caller did not supply already survive through
  `merge_replication`. Do not route that side through the typed structs.
- Do not change the serde defaults of `ReplicationRule`. Decoding a missing priority as 0 is
  requirement R8 of the bucket-replication-config spec.
- `default_retention` exists only on update. Do not add it to create.

## Bottom line

All of these pass, with output in the PR:

- `make verify`
- `cargo test --locked --no-default-features --features reqwest-backend --all-targets`
- `cargo clippy --locked --no-default-features --features unstable-data-plane --all-targets -- -D warnings`
- `make changelog-check`
- `make semver-check` fails only with the breaks listed in the changelog entry.

`grep -n "Result<Self" src/buckets/cors.rs src/buckets/lifecycle.rs src/buckets/replication.rs` finds
no `with_*` builder, and the T1 JSON literals are unchanged from the first commit.
