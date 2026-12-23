---
type: Plan
title: "Document missing webhook event IDs"
description: "State that a missing eventId parses as empty and must not be used as a deduplication key."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Document missing webhook event IDs

Closes #350.

A webhook event without `eventId` parses with an empty ID. The docs tell callers to deduplicate on
that field and do not mention the empty case, so a caller could treat unrelated events as duplicates
and drop them.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Missing or empty `eventId` | Keep parsing it as an empty string. Document that an empty ID means unknown and must not be used as a key | Rejecting the payload: the feature spec requires absent fields to default, and one such event would discard every other event in the delivery |
| Type of `event_id` | Unchanged `String` | `Option<String>`, a breaking change for a case B2 is not known to send |
| HMAC constructor error | Keep the mapping and add a one-line comment: HMAC accepts any key length, so the branch cannot run | `expect`, which adds a panic path to verification code |
| Two-step parse | Keep it and add a one-line comment: serde also accepts arrays for structs, so non-object entries are rejected first | Removing it, which would accept `{"events":[[]]}` |

## Out of scope

- Any runtime behavior, including signature verification.
- Freshness or replay helpers.

## Files that change

- `src/notifications.rs`: module docs, `Event` and `event_id` docs, two comments.
- `docs/product-specs/features/bucket-inbound-webhook/spec.md`: the deduplication text.
- `tests/webhook.rs`: one test.
- `.changes/unreleased/`: one `Fixed` entry.

## Task breakdown

### T1: pin the current behavior
files: `tests/webhook.rs`; depends: independent
- One delivery with three events: a normal ID, an absent `eventId` and an empty `eventId`. Assert all
  three parse, the last two have an empty `event_id`, and the first keeps its ID.
- Keep the existing non-object entry coverage. If `{"events":[[]]}` is not covered, add it.
- verify: the tests pass at once. They record existing behavior, so report them as characterization
  tests, not as a red-to-green cycle.

### T2: documentation and comments
files: `src/notifications.rs`, the feature spec, `.changes/unreleased/`; depends: T1
- Module docs and `event_id` docs: deduplicate on a non-empty `event_id`; an empty value means B2 sent
  no ID, so process the event without deduplicating on it.
- Update the matching sentence in the spec.
- Add the two comments from the decision table.
- Changelog, recording the choice: "Document that webhook events without an `eventId` parse with an
  empty `event_id`, which must not be used as a deduplication key. Parsing is unchanged."
- verify: `make doc` and `make changelog-check` pass.

## Waves

Wave 1: T1. Wave 2: T2.

## Gotchas

- The changelog check requires an entry because `src/` changes, even though behavior does not.

## Bottom line

`make verify` passes, and the diff of `src/notifications.rs` contains only comments and docs.
