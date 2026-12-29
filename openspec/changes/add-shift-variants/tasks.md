# Tasks

## 1. Scope

- [x] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [x] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation (Set 4 scope)

- [x] 2.1 Non-ink Shift costs (discard, ink-drop removal) through the existing cost expression.
- [ ] 2.2 Universal Shift, Duo Shift (two underlying characters, dual-named counts once), Combo Shift, temporary Shift, and Shift onto non-characters. *(deferred: loud blockers; needs multi-target stacks and delayed triggers)*
  - Measured (2026-12-28 all-sets dry run, `all-sets-probe-archive:probe/report.md`): 12
    named-keyword blockers remain — set 7 ×2 (`Universal Shift`,
    `Puppy Shift`), set 13 ×10 (`Duo` 1, `Combo` 2, `Temporary` 4
    including "Temporary Red Panda Shift", `Potato` 1, `Madrigal` 1,
    `Floodborn` 1). Sets 3, 4, 6, and 14 are clean.
- [ ] 2.3 Combined Shift variants satisfy all conditions together (CR 8.10.9). *(deferred)*
- [ ] 2.4 Effects overriding valid Shift targets. *(deferred)*
- [x] 2.5 Importer derives the variant from the research reminder text and fails loudly on an unknown one.
- [x] 2.6 Either-name target requirement, faithful keyword reminder generation, and exact printed-reminder check.

## 3. Verification

- [x] 3.1 Tests for every scenario in the spec delta.
- [x] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
