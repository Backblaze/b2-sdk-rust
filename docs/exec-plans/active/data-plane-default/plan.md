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
existing `default` list. No new code paths, no new dependencies beyond what `unstable-data-plane`
already pulls in (`hmac`, `cap-std`, `cap-fs-ext`).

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
*Open question for a maintainer, not blocking this plan:* should the feature additionally be removed
from the "preview" wording in docs/usage-guide.md and its own doc comment now that it's part of the
default build? Addressed in task breakdown below, not left silent.

## Out of scope
- Renaming the feature flag.
- Any change to `transport::ReqwestTransport`'s public name (issue #357, separately tracked, 0.2.0).
- Stabilizing any other feature under `unstable-*` naming, if any exist.

## Files that change
- `Cargo.toml`: `default = ["reqwest-backend", "unstable-data-plane"]`.
- `README.md`: quick start demonstrates an actual upload/download without extra feature flags.
- `docs/usage-guide.md`: remove "preview"/"unstable" wording for file operations where it now
  contradicts being on by default; keep the feature flag documented for `default-features = false`
  users.
- Item-level rustdoc on `unstable-data-plane`-gated items (`UploadOptions`, `Client::files()`, etc.):
  update any "this is a preview API" wording that would now be misleading for default-feature users.
- `.changes/unreleased/<fragment>.yaml`: call out the behavior change explicitly (callers who relied on
  `default-features = false` without the data plane see no change; everyone else gains upload/download
  by default).

## Task breakdown

T1 — Add the feature to `default`
     files:   Cargo.toml
     depends: [independent]
     verify:  fresh `cargo add backblaze` (or `cargo check` against a scratch crate depending on this
              crate by path with no extra features) compiles code using `Client::files()` and
              `UploadOptions`.

T2 — README quick start performs a real upload/download
     files:   README.md
     depends: [depends on: T1]
     verify:  `cargo test --doc --all-features` passes; the example compiles with only default
              features (no `--all-features` needed for this specific doctest).

T3 — Remove now-misleading "preview"/"unstable" wording
     files:   docs/usage-guide.md, item-level rustdoc under `unstable-data-plane`
     depends: [depends on: T1]
     verify:  `cargo doc --no-deps --all-features` builds clean; manual read-through confirms no
              surviving claim that upload/download is opt-in-only.

T4 — Changelog fragment documenting the behavior change
     files:   .changes/unreleased/
     depends: [independent]
     verify:  `make changelog-check` passes; fragment explicitly states defaults changed.

Wave 1 -> T1, T4 (independent)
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
scratch crate with no extra features compiles and runs an upload against the simulator; `make
changelog-check` passes.
