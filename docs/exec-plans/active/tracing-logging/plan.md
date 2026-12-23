---
type: Plan
title: "Structured tracing logging with allowlist redaction"
description: "Add tracing instrumentation for requests, retries, timings and failures. Redaction is allowlist-based, not denylist-based. Closes GitHub issue #343."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---

# Plan: tracing logging

Audit-driven improvement: the crate emits no logs today (no `tracing`/`log` call sites in `src`; the
usage guide states there is no verbose logging control). Operators cannot see requests, retries,
timings or failures. Anthropic's Rust SDK exposes `tracing` behind the standard env filter
(`RUST_LOG=anthropic=debug`); this plan gives the same capability.

**Security decision, already made and binding on this plan (do not revisit without a new decision):**
application keys and SSE-C customer encryption keys are never logged, at any level. Bucket names, file
names, sizes, status codes and retry counts are logged — they are operational identifiers, not secrets,
matching how AWS/GCS SDKs treat them. Closes https://github.com/Backblaze/b2-sdk-rust/issues/343.

**Cross-link, binding:** a parallel audit finding (tracked privately) showed `src/secret.rs`'s
`credential_field` is a **denylist** — a fixed list of secret-sounding field names, so an unlisted
secret-bearing field silently isn't redacted. This plan must not build logging on top of that denylist.
Instead, logging uses an **allowlist**: only fields explicitly named below are ever interpolated into a
log event. Everything else is either omitted or passed only as a `Secret<T>` (whose `Debug`/`Display`
already print a fixed `[REDACTED]`, per `src/secret.rs`) — never as a raw string.

## Lean-code ladder
- Reuse `Secret<T>` (`src/secret.rs`) for anything secret-shaped instead of inventing new redaction.
- Reuse the existing request/retry/error structures (`CallClass`, `RetryPolicy`, `Error`/`ErrorKind` in
  `src/retry/policy.rs`, `src/error.rs`) as the source of fields to log — don't add parallel state.
- Add exactly one new dependency, `tracing` (the Rust ecosystem standard; `tracing-subscriber`'s
  `EnvFilter` is the operator-facing consumption path, left to the application, not this crate).

## Decisions

**Chosen: `tracing`, not `log`.** `tracing` supports structured fields natively (no string
interpolation needed for the allowlisted fields), which makes the allowlist boundary mechanically
enforceable — a reviewer can grep for `%` or `?` on anything that isn't a named field. `log` would
invite ad hoc `format!()` strings that can accidentally include a secret.
*Rejected:* `log` crate — weaker structured-field story, matches an older precedent, not what Anthropic's
own SDK uses.

**Chosen: an optional `logging` Cargo feature, included in `default`.** Mirrors Anthropic's SDK (`log`
feature, default-on) and lets a size-sensitive consumer opt out with `default-features = false` plus
re-adding the features they need.
*Rejected:* unconditional dependency — forces the `tracing` dependency tree on every consumer with no
opt-out; inconsistent with how this crate already treats `unstable-data-plane`/`simulator` as opt-in
building blocks.

**Chosen: target naming `concat!(env!("CARGO_PKG_NAME"), "::http")`** (resolves to `backblaze::http`),
matching Anthropic's own `TARGET`/`BODY_TARGET` pattern (`anthropic::http`, `anthropic::http::body`) so
operators familiar with that convention transfer the knowledge.
*Rejected:* a hardcoded `"backblaze"` string literal — breaks if the crate is ever renamed; the `env!`
macro keeps it correct automatically.

**Chosen allowlist of fields that may be logged (exhaustive; nothing outside this list is logged):**
- `method`, `path` (percent-decoded, with any query string stripped before logging — B2 URLs do not
  carry secrets in the path itself, but strip defensively since this is the one point where it's cheap)
- `bucket_id`, `bucket_name`, `file_id`, `file_name`
- `status` (HTTP status code), `b2_code` (B2's error code string)
- `request_id` (B2's `X-Bz-*` request correlation header, if present)
- `attempt`, `max_attempts`, `backoff_ms` (from `RetryPolicy`/the retry executor)
- `duration_ms`
- `bytes` (request/response body size, never body content)

**Explicitly never logged, enumerated (not "everything else is denylisted" — this is the allowlist's
negative space, stated for reviewer clarity, not a second mechanism):** the application key ID's
secret half, the authorization token, any `Secret<T>`-wrapped value exposed via `.expose()`, SSE-C
customer keys and their MD5 digests, the `Authorization` header value, full request/response bodies.

## Out of scope
- Logging request/response bodies, even at trace level — no acceptance criterion asked for this, and
  it reopens exactly the leak class this plan exists to avoid.
- OpenTelemetry integration (Anthropic has it; explicitly flagged as "don't copy yet" in the original
  comparison — no customer ask for it here).
- Changing `credential_field`'s denylist-vs-allowlist design in `src/secret.rs` itself — that is a
  separate, already-filed finding (private repo, security-tracked). This plan does not depend on that
  finding landing first; it simply doesn't use `credential_field` for its own redaction boundary.

## Files that change
- `Cargo.toml`: add `tracing` dependency; new `logging` feature (default-on) gating the instrumentation; add `tracing-subscriber` with `env-filter` as a dev-dependency so the doctest and capture test compile.
- `src/log.rs` (new): the allowlisted field set as a typed struct (not a stringly-typed map), a
  `CallLog`-style helper (name taken from Anthropic's own pattern, reimplemented here, not copied) that
  emits `tracing::debug!`/`tracing::warn!` events carrying only the allowlisted fields.
- `src/client.rs`, `src/retry/mod.rs`, `src/files/download.rs`, `src/files/upload.rs`, and
  `src/buckets/mod.rs`: instrument request start, retry, and completion/failure with the new log
  helper. Streaming downloads and authorization use their own request paths; named operations
  supply their names directly without parsing request bodies. The retry loops are separate.
- `docs/usage-guide.md`: replace the "no verbose logging control" statement with real instructions
  (`RUST_LOG=backblaze=debug`).
- `src/lib.rs` crate-level docs: add the logging section matching Anthropic's docs.rs pattern (this
  overlaps issue #339's landing-page rewrite — coordinate so the two PRs don't both touch the same
  `//!` block; if #339 has already merged by the time this is implemented, this plan only adds the
  logging subsection).
- `tests/`: a test that installs a capturing `tracing` subscriber, performs an operation with a known
  secret value in scope (a fake API key, a fake auth token, a fake SSE-C key), and asserts the captured
  log output contains **none of the wire forms the SDK actually emits** — not the raw secret bytes.
  *Correction (panel review, round 1):* the original draft asserted the log doesn't contain the raw
  32-byte SSE-C key or the raw key string as a substring. `SseCustomerKey` never puts raw bytes on the
  wire at all (`src/encryption.rs:74-75,125-140` only ever produces `STANDARD.encode(key)` and
  `STANDARD.encode(md5_digest)` for the `x-bz-server-side-encryption-customer-key`/`-key-md5` headers),
  and the application key only reaches a string as `Basic {base64(keyId:key)}`
  (`src/client.rs:1195-1196`). A test that greps only for raw bytes passes while all three leak in their
  real, wire-accurate encoded form. The test must independently compute and search for: `base64(ssec_key)`,
  `base64(md5(ssec_key))`, `base64(f"{key_id}:{application_key}")`, and the raw auth token the simulator
  issues (the original draft never seeded or checked the auth token at all, despite listing it as never
  logged). State explicitly in the test what it does *not* cover (e.g. it cannot prove no *other*,
  unanticipated secret form leaks — only that these known wire and raw forms don't).
- A documentation example (not just prose) showing how to actually see log output: enable the
  `logging` feature (if building with `default-features = false`) and install a
  `tracing-subscriber::fmt().with_env_filter(EnvFilter::from_default_env())`-style subscriber before
  any SDK call. *Correction (panel review, round 1):* `RUST_LOG=backblaze=debug` alone produces zero
  output without an installed, filter-aware subscriber — the plan's own Gotchas section already says
  subscriber installation is the application's job, but the docs task didn't actually show how,
  leaving a user who copies only the env-var instruction seeing nothing and concluding logging doesn't
  work.
- `.changes/unreleased/<fragment>.yaml`.

## Task breakdown

T1 — Add `tracing` dependency and `logging` feature
     files:   Cargo.toml
     depends: [independent]
     verify:  `cargo check --no-default-features --features reqwest-backend,unstable-data-plane` still
              builds without enabling this crate's direct `tracing` dependency. `hyper-util`
              already pulls `tracing` transitively with `reqwest-backend`, so the crate cannot
              remove it from the whole dependency tree with that feature enabled.

T2 — Allowlisted log field struct + emission helper
     files:   src/log.rs (new)
     depends: [depends on: T1]
     verify:  unit test constructs the struct from each allowlisted field; compiles with `logging` on
              and off.

T3 — Instrument the request/retry loop
     files:   src/client.rs, src/retry/mod.rs, src/files/download.rs, src/files/upload.rs,
              src/buckets/mod.rs
     depends: [depends on: T2]
     verify:  manual run with `RUST_LOG=backblaze=debug` against the simulator shows request, retry and
              completion events with the allowlisted fields populated. `retry::run` logs its
              1-based operation attempt and class budget; `run_upload` logs its 1-based transfer
              attempt and transfer budget for both 429 reuse and URL renewal; download resume logs
              the cumulative failed transfer attempt and transfer budget before the next Range
              request (the nested request retry executor starts at 1 with its remaining budget);
              the 401 refresh gate logs 1 of 1 per operation (authorize's own retries use api_tries).
              `backoff_ms` is always the computed sleep, including Retry-After when honored.

T4 — Redaction regression test, wire-form accurate
     files:   tests/ (new)
     depends: [depends on: T3]
     verify:  test seeds a fixture SSE-C key, application key ID + key, and the simulator's issued auth
              token; independently computes `base64(key)`, `base64(md5(key))`, and
              `base64(f"{key_id}:{key}")` per `src/encryption.rs` and `src/client.rs`'s own encoding;
              checks those values plus the raw application key, account token, and upload-URL token
              against captured log output. A rejected SSE-C download and terminal failure emit warnings.
              Test fails (red) if a secret value's *encoded* form is temporarily spliced into the log
              helper during development, confirming the test actually catches a realistic leak — not
              just a raw-bytes leak that can't occur. This red/green check happens once during
              implementation, not kept in the suite.

T5 — Docs: logging section + a working setup example
     files:   docs/usage-guide.md, src/lib.rs
     depends: [depends on: T3]
     verify:  `cargo doc --no-deps --all-features` builds clean; `cargo test --doc --all-features`
              passes; the docs include a compiling example that installs a `tracing-subscriber`
              `EnvFilter`-based subscriber (not just the `RUST_LOG` env var alone) so a reader who
              copies the example actually sees output.

T6 — Changelog fragment
     files:   .changes/unreleased/
     depends: [independent]
     verify:  `make changelog-check` passes.

Wave 1 -> T1, T6 (independent)
Wave 2 -> T2 (after T1)
Wave 3 -> T3 (after T2)
Wave 4 -> T4, T5 (after T3, independent of each other)

## Gotchas
- `tracing` field interpolation: using `%field` (Display) or `?field` (Debug) on anything not in the
  allowlisted struct is exactly the mistake this plan exists to prevent — review every log call site
  for this specifically, not just run the redaction test once.
- A `Secret<T>`'s `Debug`/`Display` already print `[REDACTED]` by design (`src/secret.rs`), so logging a
  `Secret<T>` field directly is actually safe — but logging the result of `.expose()` on one is not.
  Don't let `.expose()` call sites multiply just to feed logging; if a log call site needs an exposed
  secret for any reason, that is a design error, not an allowed path.
- Watch for interaction with the files/transport refactors already filed from the audit (issues #351,
  #357 — parallel-download cleanup, transport backend rename): this plan adds call sites in the same
  area. Sequence rather than parallelize if both are in flight on real branches at once.
- `RUST_LOG` filtering is the *application's* responsibility via `tracing-subscriber`; this crate only
  emits events, it does not install a subscriber (would conflict with the host application's own).

## Bottom line verification
`make verify` green with the `logging` feature on and with `--no-default-features
--features reqwest-backend,unstable-data-plane` (logging off); the wire-form-accurate redaction
regression test passes (checks the actual base64/Basic-auth encodings the SDK emits, not raw secret
bytes); a documented setup with an installed `tracing-subscriber` EnvFilter and
`RUST_LOG=backblaze=debug` against the simulator shows readable, allowlist-only log output for a
request, a retry, and a failure; `cargo clippy --all-targets --all-features -- -D warnings` clean.
