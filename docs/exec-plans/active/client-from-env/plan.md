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

**Chosen: `from_env()` delegates to a crate-private `from_env_with(options: ClientOptions) ->
Result<Self>`, which reads the two variables and then calls `Self::new(id, key, options)`.**
`from_env()` is just `Self::from_env_with(ClientOptions::new())`. This is the offline test seam: a
test calls `from_env_with` with `ClientOptions::new().with_transport(Arc::new(sim.clone()))
.with_danger_accept_any_host()` (the existing `tests/client_auth_persistence.rs` pattern) so the
present-variables path is verified against the in-crate `Simulator`, never the production endpoint.
*Rejected (original plan, now corrected):* `from_env()` hard-wired to `ClientOptions::new()` with no
seam — panel review (round 1) confirmed this makes the present-variables case untestable offline: CI
either skips the test (gated on live credentials) or the test only asserts `kind() !=
InvalidConfig`, which still passes if `from_env` swapped the id and key (the resulting Api/Transport
error looks the same either way).

**Chosen test for the present-variables path: set the env vars to a known fixture id/key, construct
the client via `from_env_with` against a `Simulator` preloaded to accept exactly that fixture, and
assert the authorize call succeeds.** Swap the id and key in the test fixture as a second case and
assert it does *not* succeed — this is what actually pins "the present values reach the authorize
call" rather than merely "some call happened and didn't look like a config error."
*Rejected:* asserting only `kind() != InvalidConfig` — confirmed by panel review to pass even when
`from_env` reads the wrong variable into the wrong field.

## Out of scope
- Any change to `Client::new`'s signature or behavior.
- Config file or profile-based credential loading (not requested, not in the issue).
- Reading any variable beyond the two key fields.

## Files that change
- `src/client.rs`: add a crate-private `async fn from_env_with(options: ClientOptions) ->
  Result<Self>` that reads both variables via `std::env::var`, mapping a missing/empty value to
  `Error::invalid_config(...)` using the same helper `Client::new`'s own validation uses today (check
  the exact existing helper/call site for empty id/key before citing a line number — the panel found
  the originally-cited line pointed at `invalid_url_host`, not `invalid_config`), then delegates to
  `Self::new(id, key, options)`. Add `pub async fn from_env() -> Result<Self>` as
  `Self::from_env_with(ClientOptions::new()).await`.
- `README.md`: quick start uses `Client::from_env().await?` (it is an async fn — the original plan draft
  said `Client::from_env()?`, which panel review confirmed does not compile: `?` cannot be applied to
  `impl Future`).
- `src/lib.rs`: add a `#[cfg(all(doctest, feature = "reqwest-backend"))] #[doc =
  include_str!("../README.md")] struct ReadmeDoctests;`-style item (mirroring Anthropic's own SDK
  pattern) so the README is actually compiled by `cargo test --doc`, not merely assumed correct. Without
  this, T3's verify step cannot catch a broken README snippet (panel review confirmed this exact gap —
  issue #340's new CI job only compiles rustdoc `///`/`//!` comments, not README.md).
- `tests/`: a test module covering: (1) both variables missing -> `InvalidConfig`; (2) one variable
  empty -> `InvalidConfig`; (3) both variables set to a fixture value, routed through `from_env_with`
  against a `Simulator`-backed `ClientOptions` (see Decisions above) -> authorize succeeds; (4) the
  fixture id/key swapped -> authorize does not succeed. Tests that set process env vars must run with
  the repo's existing env-mutation-safe pattern (see `src/auth/store_tests.rs`'s `CHILD_DIR`-style
  child-process isolation, or `#[serial]` if the repo already uses a serializing test attribute for
  env-touching tests — check before adding a new one).
- `.changes/unreleased/<fragment>.yaml`.

## Nits from panel review (fix alongside the above, low cost)
- Cite the actual existing empty-id/key validation call site before using it in `from_env_with` — the
  original draft cited a line that resolves to `invalid_url_host`, not `invalid_config`.
- Add rustdoc on `Client::from_env()` covering: which two variables it reads, that it uses
  `ClientOptions::new()` (default transport/timeouts — use `Client::new` directly for custom options),
  that it's async, and what error kind a missing/empty variable produces.
- With `default-features = false` (no transport backend compiled in), `from_env()` with both variables
  set still returns `InvalidConfig` ("no transport available"), the same kind as a missing variable.
  Document this in the rustdoc so a caller doesn't assume `InvalidConfig` always means "set your env
  vars."

## Task breakdown

T1 — Add `from_env_with` + `Client::from_env()`
     files:   src/client.rs
     depends: [independent]
     verify:  `cargo build --all-features` compiles; manual check that a missing variable returns
              `ErrorKind::InvalidConfig`, not a panic.

T2 — Tests for missing/empty/present/swapped variables
     files:   tests/ (new or existing env-focused test file)
     depends: [depends on: T1]
     verify:  `cargo test --locked --all-features` green; missing/empty asserts `InvalidConfig`;
              present-fixture asserts the `Simulator`-backed authorize succeeds; swapped-fixture
              asserts it does not succeed; no test leaves a mutated env var for a later test.

T3 — README quick start + make it actually compile
     files:   README.md, src/lib.rs
     depends: [depends on: T1]
     verify:  `cargo test --doc --all-features` passes AND specifically exercises the README (confirm
              the new `include_str!("../README.md")` doctest item appears in the doctest run output,
              not just that the suite passes); `Client::from_env().await?` is the exact snippet.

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
