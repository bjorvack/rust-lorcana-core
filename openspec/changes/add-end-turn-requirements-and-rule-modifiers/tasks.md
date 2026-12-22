# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 General end-turn requirements ("must quest or challenge each turn if able") replacing Reckless-only flags without changing Reckless behavior.
- [ ] 2.2 Per-player lore win threshold derived from rule modifiers (for example opponents need 25 lore) with the revert-on-leave question verified against current rules.
- [ ] 2.3 Definition-authored deck modifications: `deck_modifications` on `CardDefinition`, replacing the external `FormatRules::card_modifications` map.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
