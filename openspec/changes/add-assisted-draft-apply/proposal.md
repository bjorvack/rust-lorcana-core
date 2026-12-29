# Proposal

## Why

The exact-template tier matches 0 of set 3's 90 pending abilities and 1
of set 4's 112; the all-sets probe measures a 17% exact-match floor on
the writable later sets. The residue is dominated by near-misses — a
landed family plus one qualifier, filter, or extra clause — that are
authored by hand today even though the family already names the shape.
The proposed-encoding contract defines the rules; the missing piece is
the CLI tier that turns near-misses into reviewable proposals instead of
blank-page authoring.

## What Changes

- `draft --propose` (id or `--set N`): for each placeholder the
  exact-match tier refuses, emit the nearest owning family's expansion as
  a reviewable proposal — the family, the typed holes it filled, the
  proposed typed encoding, and a normalized diff against the placeholder
  text's remainder. Proposals write nothing under `cards/`.
- `draft --approve`: write exactly an approved proposal's encoding after
  re-validating it (registry validation, placeholder-text drift check);
  written cards are `Encoded`, never `Verified`, and record the assisted
  provenance per the contract.
- Refusals stay loud: a placeholder with no owning family, a proposal
  whose clause the vocabulary cannot express, or a drifted placeholder
  each refuse with a diagnostic instead of guessing.
- **BREAKING** none: `draft` without flags keeps its report behavior;
  `--apply` is unchanged.

## Capabilities

### Modified Capabilities

- `card-import`: the draft command gains a propose/approve tier between
  exact-match apply and hand authoring, with read-only proposals and
  explicit, re-validated writes.

## Impact

- `crates/lorcana-cli/src/draft.rs`, `draft_apply.rs`,
  `draft_templates.rs` (family proposal reuse), `docs/set-workflow.md`
  (tier flow section, per `add-proposed-encoding-contract`).
- Depends on `add-proposed-encoding-contract` for the tier vocabulary and
  approval rules. Consumed by the set-3/4 batch campaign and later sets.
