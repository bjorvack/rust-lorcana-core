# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 Non-ink Shift costs (discard, banish, exert) through the existing cost expression.
- [ ] 2.2 Universal Shift, Duo Shift (two underlying characters, dual-named counts once), Combo Shift, temporary Shift, and Shift onto non-characters.
- [ ] 2.3 Combined Shift variants satisfy all conditions together (CR 8.10.9).
- [ ] 2.4 Effects overriding valid Shift targets.
- [ ] 2.5 Importer derives the variant from the research reminder text and fails loudly on an unknown one.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
