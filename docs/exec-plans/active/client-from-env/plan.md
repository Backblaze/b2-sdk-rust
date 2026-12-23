---
type: Plan
title: "Client::from_env() constructor"
description: "Add a zero-argument constructor that reads B2_APPLICATION_KEY_ID / B2_APPLICATION_KEY, closing GitHub issue #341."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---

# Plan: Client::from_env()

Audit-driven improvement (not part of the original Wave spec system): comparison against Anthropic's
Rust SDK found our only constructor is `Client::new(key_id, key, options)` — callers read
`B2_APPLICATION_KEY_ID`/`B2_APPLICATION_KEY` and handle missing-variable errors themselves (the README
quick start does this by hand today). Closes https://github.com/Backblaze/b2-sdk-rust/issues/341.

## Lean-code ladder
Before writing code, apply the ladder (YAGNI -> reuse -> stdlib -> platform -> existing dep -> few lines ->
only then new code; MIT, github.com/DietrichGebert/ponytail). This stays within rung 6: a thin wrapper
around the existing `Client::new`, no new abstraction.

## Decisions

**Chosen: reuse `ErrorKind::InvalidConfig` for a missing/empty variable.** It already exists
(`src/error.rs:49`) and is used for exactly this class of problem (`Error::invalid_config`, `:132`).
*Rejected:* a new `ErrorKind` variant — would duplicate an existing, correctly-scoped kind.

**Chosen: read only `B2_APPLICATION_KEY_ID` and `B2_APPLICATION_KEY`.** Matches the two variables the
README already documents and the issue scope.
*Rejected:* also reading an endpoint/region override env var — no such override exists in
`ClientOptions` today, and inventing one is out of scope for this issue.

**Chosen: `Client::from_env()` takes no arguments and uses `ClientOptions::new()` (the existing
default).** A caller who needs custom options still uses `Client::new(..)` directly.
*Rejected:* `from_env(options: ClientOptions)` — adds a parameter for a case `Client::new` already
covers; keeps the quick-start one-liner Anthropic-style.

## Out of scope
- Any change to `Client::new`'s signature or behavior.
- Config file or profile-based credential loading (not requested, not in the issue).
- Reading any variable beyond the two key fields.

## Files that change
- `src/client.rs`: add `pub async fn from_env() -> Result<Self>` near `Client::new`, calling
  `std::env::var` for both variables and mapping a missing/empty value to
  `Error::invalid_config("B2_APPLICATION_KEY_ID is not set")` (and the key equivalent), then
  delegating to `Self::new(id, key, ClientOptions::new())`.
- `README.md`: quick start uses `Client::from_env()?` in place of the manual `std::env::var` calls.
- `tests/`: a focused test module exercising present and missing/empty variable cases. Tests that set
  process env vars must run with the repo's existing env-mutation-safe pattern (see
  `src/auth/store_tests.rs`'s `CHILD_DIR`-style child-process isolation, or `#[serial]` if the repo
  already uses a serializing test attribute for env-touching tests — check before adding a new one).
- `.changes/unreleased/<fragment>.yaml`.

## Task breakdown

T1 — Add `Client::from_env()`
     files:   src/client.rs
     depends: [independent]
     verify:  `cargo build --all-features` compiles; manual check that a missing variable returns
              `ErrorKind::InvalidConfig`, not a panic.

T2 — Tests for present/missing/empty variables
     files:   tests/ (new or existing env-focused test file)
     depends: [depends on: T1]
     verify:  `cargo test --locked --all-features` green; the missing-variable case asserts
              `ErrorKind::InvalidConfig`; no test leaves a mutated env var for a later test (isolate
              per the repo's existing env-test pattern).

T3 — README quick start
     files:   README.md
     depends: [depends on: T1]
     verify:  `cargo test --doc --all-features` passes (the README is compiled as a doctest per
              issue #340's new CI job).

T4 — Changelog fragment
     files:   .changes/unreleased/
     depends: [independent]
     verify:  `make changelog-check` passes.

Wave 1 -> T1, T4 (independent)
Wave 2 -> T2, T3 (after T1)

## Gotchas
- Don't let the new test leak a mutated `B2_APPLICATION_KEY_ID`/`B2_APPLICATION_KEY` into other tests —
  Rust tests in one binary share the process environment unless isolated.
- Keep the error message free of the credential's value (there is none to leak here, but match the
  redaction discipline the rest of the crate follows).

## Bottom line verification
`make verify` green; `cargo test --locked --all-features` and `cargo test --doc --all-features` green;
`cargo clippy --all-targets --all-features -- -D warnings` clean; `make changelog-check` passes.
