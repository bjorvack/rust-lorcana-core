# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
  - Measured (2026-12-28 all-sets dry run, `all-sets-probe-archive:probe/report.md`): 32 Boost
    findings — set 10 ×18, set 11 ×14; the dry run names every card. No
    Boost wordings occur in sets 5–9, 12–14.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 General ordered stack with faceup/facedown entries; top card supplies characteristics; atomic movement with the stack.
- [ ] 2.2 Boost N: once per turn, put the deck top facedown under the card; not a play and not an activated ability instance; nobody may look at the card.
- [ ] 2.3 Cards-under reference and count/stat values, stack-position and visibility query constraints.
- [ ] 2.4 Effects that move or extract a card from under another (for example returning it to hand).

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
