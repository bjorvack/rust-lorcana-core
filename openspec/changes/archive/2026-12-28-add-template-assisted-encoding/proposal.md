# Proposal

## Why

Hand encoding is the bottleneck. Mining the Set 1 and 2 research data shows the wording is a small set of trigger prefixes combined with a small set of effect clauses (see `docs/set-expansion-plan.md`). `draft` suggests clauses for some but never writes them, by design.

## What Changes

- Extend `draft` coverage with the highest-frequency trigger and clause templates from the plan document.
- Add `draft --apply`, off by default, that writes only exact-match templates, marks the result `Encoded` not `Verified`, and leaves anything unmatched as `Unencoded`.
- Accuracy gate: re-draft sets 1 and 2 and require the applied output to equal the committed hand encoding for every matched card.
- Report: per set, share of abilities matched, applied, and left manual.

## Capabilities

### Modified Capabilities

- `card-import`: see the spec delta.

## Impact

Policy change: today docs forbid writing drafts into card files because an unreviewed draft once landed. Needs owner sign-off. Estimated: 1 to 2 days.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
