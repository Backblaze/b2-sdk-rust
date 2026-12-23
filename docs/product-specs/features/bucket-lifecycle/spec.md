---
type: Spec
title: "Bucket lifecycle rules"
description: "Numbered requirements and design for typed lifecycle rules on bucket create and update."
status: draft
stale_after: 2027-05-30T00:00:00Z
owner: team:applied-ai
implements: docs/product-specs/features/bucket-lifecycle/intent.md
---

# Spec: Bucket lifecycle rules
From: [intent](../../../product-specs/features/bucket-lifecycle/intent.md) (Felipe Fumero). Status: ready for review.
Covers capability: `bucket.lifecycle`.

> **Preview** — requires the off-by-default `unstable-data-plane` feature; may change before release.

**Evidence.** Verified live: rule intervals and create/read/keep/replace/clear. Local invalid-rule
checks ran in live mode. Lifecycle execution was outside the checks.
[Demo evidence](../../live-verification.md#bucket-settings-and-keys).

## What it does
Serializes a list of `LifecycleRule` into `lifecycleRules` on create and update, parses them from list/get, and keeps or clears them per the `bucket-crud` rule. It validates each rule locally: a rule must set at least one day count, and day counts must be positive (the live-mode demo exercised local invalid-rule checks).

## What it does not do
No evaluation of when a rule fires and no preview of which files it will delete; no per-file expiry; no Object Lock interaction (`bucket-default-lock` and the lock capabilities govern retention, and locked versions are not removed by a rule before retention ends). No helper that edits one rule in place.

## Limits & caveats
A lifecycle rule deletes data irreversibly and the SDK cannot undo it, so an empty `fileNamePrefix` (the whole bucket) is accepted but documented as high risk. Rules replace the whole list; resend all of them to change one. Rules act on the service's schedule, not at request time, so a successful update does not mean anything has been deleted yet. The simulator does not enforce lifecycle policy. The service’s [100-rule limit](https://www.backblaze.com/docs/cloud-storage-lifecycle-rules) is enforced by B2, not locally.

Sources: Core SDKs page §9 (defaults); the Blazer usage guide ("Work with buckets" and the matching
reference rows); the B2 Native API v4 bucket endpoints. Where the usage guide and the Core SDKs page
disagree, the Core SDKs page wins. Wire shapes were verified against blazer `internal/b2types/b2types.go`
(path:line cited per requirement); Rust-specific choices are verified as described by each requirement.

## Requirements

- **R1.** `LifecycleRule` MUST serialize `fileNamePrefix` always, and `daysFromUploadingToHiding`, `daysFromHidingToDeleting` and `daysFromStartingToCancelingUnfinishedLargeFiles` when set; newly constructed or explicitly unset counts are omitted, while nulls from a parsed bucket remain null until edited (blazer `internal/b2types/b2types.go:80-84`, counts are `omitempty`, prefix is not) — Verify: serde round-trip test against a verbatim v4 `lifecycleRules` fixture, asserting unset counts are absent in the serialized output and `null` counts in responses are accepted (R6).
- **R2.** `BucketCreate::lifecycle_rules` MUST send `lifecycleRules` on `b2_create_bucket` — Verify: unit test asserts the request body.
- **R3.** `BucketUpdate::lifecycle_rules` of `None` MUST omit the key (keep) (blazer `b2types.go:173-175`, `b2/b2.go:312-317`) — Verify: serialization test asserts absence.
- **R4.** `BucketUpdate::lifecycle_rules` of `Some(vec![])` MUST send `"lifecycleRules":[]` (clear) (blazer `internal/b2types/update_bucket_request_test.go`, case "pointer to an empty slice sends []") — Verify: serialization test asserts the empty array.
- **R5.** A rule with all three day counts unset, or any day count of zero, MUST be rejected with `InvalidConfig` before sending. The [B2 lifecycle documentation](https://www.backblaze.com/docs/cloud-storage-lifecycle-rules) requires positive counts and at least one set count — Verify: table test asserts `InvalidConfig` and zero transport calls.
- **R6.** `list`/`get` MUST parse lifecycle rules, treating a JSON `null` or absent day count as `None` — Verify: parse test with mixed `null`, absent and numeric counts.
- **R7.** Two rules with the same `fileNamePrefix` in one request SHOULD be passed through to the service, which owns overlap policy; the SDK MUST NOT silently dedupe or reorder rules — Verify: test asserts the order and count of rules in the serialized body equal the input.
- **R8.** A service error on rules MUST surface with its B2 code and message — Verify: mock `bad_request` test via `b2_code()`.
- **R9.** Typed lifecycle rules MUST retain unknown JSON members when edited, reordered, removed or inserted, and resend each surviving rule’s own fields. This departs from blazer’s changed-list behavior to avoid losing settings in replace-all updates — Verify: inspect update requests after editing and changing the list. Known null day counts from a parsed bucket are preserved on resend until the corresponding field is edited (R1, R6).

## Design

`src/buckets/lifecycle.rs` defines a constructible `LifecycleRule` with `Option<u32>` day counts,
and a `LifecycleRules` collection returned by `Bucket::typed_lifecycle_rules`. Existing raw
`Vec<Value>` fields remain source-compatible. Typed create/update setters accept new or parsed
collections. Each parsed rule retains its own unknown fields through edits; new rules start without them. Direct use of the raw field remains a caller-controlled compatibility path.
Validation runs at the start of `create` and `update` before any transport call, including create's
existence lookup. Public rustdoc explains the empty-prefix deletion risk and provides round-trip and
keep/clear examples.

## How each constraint in the intent is met

| Constraint | Met by |
| --- | --- |
| Offline unit-testable | R1-R8 via the mock transport |
| Async, shared session | `bucket-crud` executor path |
| Keep versus clear | R3, R4 |
| Service owns overlap policy | R7 |

## Open questions from the intent

- Append helper: decided, not provided. (R7)
- Unknown fields on round-trip: decided, preserved on edited rules, unlike blazer, to avoid losing settings. (R9)

## Areas of concern

1. Irreversible deletion: a mistaken prefix removes data on the next service pass. Owner: caller; the docs carry a warning and the empty-prefix case is called out.
2. Lost update between concurrent read-modify-write callers; mitigated by `if_revision_is` in `bucket-crud` R7. Owner: Applied AI.
