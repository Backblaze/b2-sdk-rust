---
type: Plan
title: "Make the data plane available by default"
description: "Move unstable-data-plane into the crate's default features so a plain `cargo add backblaze` can upload and download. Closes GitHub issue #342."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---

# Plan: data plane on by default

Audit-driven improvement: a plain `cargo add backblaze` + the default features compiles a client that
cannot upload or download (verified: `UploadOptions` and `Client::files()` are gated behind
`unstable-data-plane`, giving `E0432`/`E0599` on a fresh crate). Upload/download is the primary reason
to use a storage SDK; Anthropic's SDK has no equivalent gate. Felipe decided: turn it on by default.
Closes https://github.com/Backblaze/b2-sdk-rust/issues/342.

## Lean-code ladder
This is additive feature-flag wiring, not new logic (rung 6 at most): add the existing feature to the
existing `default` list. No new dependencies beyond what `unstable-data-plane` already pulls in
(`hmac`, `cap-std`, `cap-fs-ext`). *Correction (panel review, round 1):* this does execute code paths
that are today compiled out of every default build — see the breaking-change decision below. "No new
code paths" in the original draft was wrong; the paths already exist, but they now run unconditionally
for default-feature callers who never ran them before.

## Decisions

**Chosen: add `unstable-data-plane` to `default = [...]` in Cargo.toml, keep the feature's name
unchanged.** Minimal, reversible, and matches the ask ("turn it on") without inventing new surface.
*Rejected:* renaming the feature (e.g. to `data-plane`) in the same change — bundles a second
unrelated decision (naming) into this one; the crate's transport-naming cleanup is already tracked
separately (https://github.com/Backblaze/b2-sdk-rust/issues/357) and either repo maintainer can fold a
feature rename into that 0.2.0 window later if wanted.
*Rejected:* leaving the feature off and only fixing docs — doesn't solve the actual gap (first
`cargo add` still can't upload).

**Chosen: existing explicit opt-in callers are unaffected.** Cargo treats listing a feature that is
already a default feature as a no-op — `features = ["unstable-data-plane"]` keeps working exactly as
before. The only behavior change is for callers who build with `default-features = false` and did not
list `unstable-data-plane`: they still don't get it, same as today.

**Confirmed breaking change (panel review, round 1) — document, don't silently accept:**
`Buckets::create`/`Buckets::update` run `cors::validate_rules`, `lifecycle::validate_rules`,
`replication::validate_configuration`, and (on update) `default_lock::validate_update`,
`merge_replication`, `prepare_file_lock` — all currently gated
`#[cfg(feature = "unstable-data-plane")]` (`src/buckets/mod.rs:229-234`, `:359-370`). Today, a
default-feature build sends an invalid CORS/lifecycle/replication/retention value straight to B2 and
gets back `ErrorKind::Api` with `status() == Some(400)`. After this change, the same call fails
**client-side** with `ErrorKind::InvalidConfig` and `status() == None` — no HTTP request happens at
all. Caller code that matches on `status() == Some(400)` or `ErrorKind::Api` for these specific
mistakes stops matching. `create`/`update`/`list` also start running `capture_identity` on every
returned `Bucket` (same gate).
*Chosen:* document this explicitly as a breaking change in the changelog fragment (not just "defaults
changed") and in this plan's T3, since it's a real caller-visible behavior migration, not only a
compile-time gate flip.
*Rejected:* treating it as a non-issue because "the validation is strictly better" — stricter
validation that changes the error shape callers match on is still a breaking change by this crate's own
semver policy (constructed vs. decoded defaults, rejected inputs).

**Confirmed test-coverage loss (panel review, round 1) — must be fixed, not just noted:**
`tests/feature_gate.rs` is `#![cfg(not(feature = "unstable-data-plane"))]` for its *entire file*,
including `production_build_cannot_enable_any_host_override` — a **security-relevant regression test**
confirming the dangerous host-override cannot be enabled in a release build. Once `unstable-data-plane`
is in `default`, this file compiles to nothing under the prior default and all-feature test commands
in `.github/workflows/ci.yml` and `Makefile`; the prior no-default CI job only ran clippy. The
`#[cfg(not(feature = "unstable-data-plane"))]` match arms in
`src/error_tests.rs:522,562,570` are lost the same way. **A CI/Makefile job that tests with
`--no-default-features --features reqwest-backend` must exist before this change ships**, or the
security test silently stops running with no red signal anywhere.

*Open question for a maintainer, not blocking this plan:* should the feature additionally be removed
from the "preview" wording in docs/usage-guide.md and its own doc comment now that it's part of the
default build? Addressed in task breakdown below, not left silent. *Decision, made:* yes — these APIs
no longer carry the "outside the stability guarantees" exemption once they are the default experience;
`src/lib.rs:55-56`'s carve-out is removed, not just reworded, and the changelog says so explicitly so
users who relied on the exemption notice the change.

## Out of scope
- Renaming the feature flag.
- Any change to `transport::ReqwestTransport`'s public name (issue #357, separately tracked, 0.2.0).
- Stabilizing any other feature under `unstable-*` naming, if any exist.

## Files that change
- `Cargo.toml`: `default = ["reqwest-backend", "unstable-data-plane"]`.
- `README.md`: quick start demonstrates an actual **upload and download** without extra feature flags
  (not upload alone — panel review confirmed an upload-only check lets a broken default-build download
  path ship unnoticed). Remove the remaining "Preview APIs" / "off-by-default `unstable-data-plane`"
  paragraph (around `README.md:22`) — it's now the default.
- `docs/usage-guide.md`: remove "preview"/"unstable" wording for file operations where it now
  contradicts being on by default; keep the feature flag documented for `default-features = false`
  users.
- `src/lib.rs`: crate-level introduction, feature table's `unstable-data-plane` row ("Default: No"),
  and the "outside the stability guarantees" sentence — all now wrong.
- `ARCHITECTURE.md`: the `## Feature availability` section's "Preview — requires the off-by-default
  `unstable-data-plane` feature" line (`:23`) — the gated capability list there needs a correct
  on/off-by-default description after this change.
- Item-level rustdoc on `unstable-data-plane`-gated items (`UploadOptions`, `Client::files()`, etc.):
  update any "this is a preview API" wording that would now be misleading for default-feature users.
- `.github/workflows/ci.yml` and `Makefile`: add a `cargo test --no-default-features --features
  reqwest-backend --all-targets` job/target so `tests/feature_gate.rs` (including the
  security-relevant `production_build_cannot_enable_any_host_override`) and the
  `#[cfg(not(feature = "unstable-data-plane"))]` arms in `src/error_tests.rs` keep running.
- `tests/default_features.rs` and `scripts/tests/test_data_plane_feature.py`: pin the
  default-feature round trip and update the old opt-in-only assertion.
- `.changes/unreleased/Changed-<generated>.yaml`: generate with Changie, use `kind: Changed`,
  start the body with `**Breaking:**`, and state explicitly: (1) upload/download
  are now default; (2) bucket CORS/lifecycle/replication/retention validation now happens client-side
  (`InvalidConfig`, no HTTP request) instead of server-side (`ErrorKind::Api`, `status() ==
  Some(400)`) for default-feature callers — code matching on the old shape must be updated; (3) the
  "preview, outside stability guarantees" exemption for these APIs is removed.

## Task breakdown

T1 — Add the feature to `default`
     files:   Cargo.toml
     depends: [independent]
     verify:  fresh `cargo add backblaze` (or `cargo check` against a scratch crate depending on this
              crate by path with no extra features) compiles code using `Client::files()` and
              `UploadOptions`.

T2 — README quick start performs a real upload AND download
     files:   README.md
     depends: [depends on: T1]
     verify:  `cargo test --doc --all-features` passes; separately, a default-features-only scratch
              crate (path dependency, not `cargo add`) uploads known bytes to the simulator, downloads
              them back through the same README-documented path, and asserts byte equality. A committed
              default-feature integration test uses a local fake HTTP transport and runs in CI; CI
              checks that its test name is listed so removing the default feature cannot silently skip it.

T3 — Remove now-misleading "preview"/"unstable" wording, crate-wide
     files:   docs/usage-guide.md, src/lib.rs, ARCHITECTURE.md, README.md "Preview APIs" section,
              item-level rustdoc under `unstable-data-plane`
     depends: [depends on: T1]
     verify:  `cargo doc --no-deps --all-features` builds clean; grep confirms no surviving "preview",
              "off-by-default `unstable-data-plane`", or "outside the stability guarantees" claim about
              upload/download/keys/sync/encryption/notifications/typed bucket CORS-lifecycle-retention-
              replication.

T4 — Changelog fragment documenting the behavior change
     files:   .changes/unreleased/
     depends: [independent]
     verify:  `make changelog-check` passes; generated `Changed` fragment begins `**Breaking:**`
              and names all three points
              from the Decisions section above (defaults change, validation-error-shape change,
              stability-exemption removal) — not a generic one-line summary.

T5 — Keep the no-default-features test coverage alive
     files:   .github/workflows/ci.yml, Makefile
     depends: [independent]
     verify:  `cargo test --no-default-features --features reqwest-backend --all-targets` runs
              `tests/feature_gate.rs` (confirm `production_build_cannot_enable_any_host_override`
              appears in the test list, not just that the command exits 0) and passes; the new job
              appears in `.github/workflows/ci.yml` so it runs on every PR, not just locally.

Wave 1 -> T1, T4, T5 (independent)
Wave 2 -> T2, T3 (after T1)

## Gotchas
- `cargo add backblaze` in a scratch crate pulls the *published* crate, not this branch — verify by
  building a local path-dependency scratch crate against this checkout instead (same effect, doesn't
  require a publish).
- Don't silently change the meaning of `cargo test --all-targets --all-features` runs that already
  exercised `unstable-data-plane`-gated code paths — this change only affects what's compiled when
  features are left at their defaults, not the `--all-features` CI job.
- Check `Cargo.toml`'s `[package.metadata.docs.rs]` features list (currently already includes
  `unstable-data-plane`) — no change needed there, but don't remove it.

## Bottom line verification
`make verify` green; `cargo clippy --all-targets --all-features -- -D warnings` clean; a path-dependency
scratch crate with default features only compiles and successfully uploads then downloads known bytes
against the simulator, asserting byte equality; `cargo test --no-default-features --features
reqwest-backend --all-targets` green, confirming `tests/feature_gate.rs` still runs; `make
changelog-check` passes with a generated `Changed` fragment whose body begins `**Breaking:**` and
names all three behavior changes. The committed default-feature HTTP round trip runs in CI.
