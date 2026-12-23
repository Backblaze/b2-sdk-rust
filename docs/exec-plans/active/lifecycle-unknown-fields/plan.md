---
type: Plan
title: "Keep unknown lifecycle rule fields on edit"
description: "Store unmodelled fields on each lifecycle rule so an edit no longer drops them."
status: draft
stale_after: 2027-06-23T00:00:00Z
owner: team:applied-ai
---
# Plan: Keep unknown lifecycle rule fields on edit

Closes #348.

Lifecycle updates replace the whole list. Today, changing one rule re-encodes every rule from the
fields this crate knows, so a setting B2 adds later is removed from all rules without warning. The
type also stores the same list three times to detect whether anything changed.

**Lean code.** Before writing code, stop at the first rung that holds: not needed, already in the
crate, standard library, installed dependency, one line, minimum new code.

## Decisions

| Decision | Chosen | Rejected |
|---|---|---|
| Storage | A private `#[serde(flatten)]` map of unmodelled fields on `LifecycleRule`. `LifecycleRules` holds only `rules` | Keeping raw copies beside the list and matching them to edited rules, which breaks when rules are reordered, removed or inserted |
| Existing contract | Change R9 in `docs/product-specs/features/bucket-lifecycle/spec.md`: unknown fields survive edits. The current R9 drops them, following blazer | Keeping blazer's behavior, which loses data on a replace-all update |
| Null day counts | An explicit `null` in a response is omitted when the rule is sent back. R1 already requires unset counts to be omitted and R6 already treats null and absent as equal | Tracking null separately from absent for each known field |
| Equality | Derived `PartialEq` and `Debug` include the unknown fields | Hand-written implementations that hide a real difference |

## Out of scope

- Public signatures, including `rules_mut() -> &mut Vec<LifecycleRule>`.
- An accessor for unknown fields. Callers needing raw control still have the raw bucket field.
- Validation rules in `validate_rules`.
- CORS, replication and notification rules.

## Files that change

- `src/buckets/lifecycle.rs`, `src/buckets/lifecycle_tests.rs`, `tests/buckets_lifecycle.rs`.
- `docs/product-specs/features/bucket-lifecycle/spec.md` (R9, Design, open questions) and `intent.md`
  (the unknown-fields answer).
- `.changes/unreleased/`: one `Fixed` entry.

## Task breakdown

### T1: change the contract and watch it fail
files: spec, intent, both test files; depends: independent
- Update R9 and the matching text in the spec and intent. Record that this departs from blazer and why.
- Two integration tests and one unit test assert the old loss:
  `bucket_lifecycle_r9_unchanged_preserves_and_changed_drops_unknown_members`,
  `bucket_lifecycle_changed_list_drops_unknown_members_from_all_rules` and
  `lifecycle_edits_preserve_unchanged_wire_rules_and_normalize_changed_rules`. Rename them and assert
  that the edited rule and its neighbours keep their unknown fields. This is a requirement change,
  not a weakened test.
- Add one case with two parsed rules carrying different unknown fields: remove the first, push a new
  rule, and assert the survivor keeps its own field and the new rule has none.
- verify: run the lifecycle tests → the changed assertions fail because the unknown field is missing.

### T2: store unknown fields on the rule
files: `src/buckets/lifecycle.rs`; depends: T1
- Add the flattened map, initialise it empty in `new`, and delete `original_known`, `original_raw`
  and the comparison in `encode`.
- Update the `LifecycleRules` and `rules_mut` docs, which describe the old loss.
- verify: T1 tests pass, and a test proves explicit null day counts are omitted on resend while the
  typed value stays `None`.

### T3: constructor docs and changelog
files: `src/buckets/lifecycle.rs`, `.changes/unreleased/`; depends: T2
- `LifecycleRule::new` docs state that at least one positive day count must be set before the rule is
  sent, otherwise create and update return `InvalidConfig`.
- Changelog: "Editing typed lifecycle rules keeps fields this version does not model, instead of
  dropping them from every rule."
- verify: `make doc` and `make changelog-check` pass.

## Waves

Wave 1: T1. Wave 2: T2. Wave 3: T3.

## Gotchas

- `LifecycleRule` is publicly `Serialize` and `Deserialize`, so its JSON now carries unknown fields.
  That is intended.
- Replacing a rule with `LifecycleRule::new(..)` starts clean. Only cloning or editing a parsed rule
  carries its unknown fields. State this in the `rules_mut` docs.
- Known fields must never land in the map. The null test covers this, because a null known field in
  the map would be sent back.

## Bottom line

`make verify` passes. `git grep -nE "original_(known|raw)" src` returns nothing. The public API is
unchanged.
