# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 Extend `draft` coverage with the highest-frequency trigger and clause templates from the plan document.
- [ ] 2.2 Add `draft --apply`, off by default, that writes only exact-match templates, marks the result `Encoded` not `Verified`, and leaves anything unmatched as `Unencoded`.
- [ ] 2.3 Accuracy gate: re-draft sets 1 and 2 and require the applied output to equal the committed hand encoding for every matched card.
- [ ] 2.4 Report: per set, share of abilities matched, applied, and left manual.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
