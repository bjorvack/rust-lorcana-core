# Tasks

## 1. Typed matrix

- [ ] 1.1 Move the matrix types into `lorcana-cards` with `Status` and `Family` enums, and verify loading rejects unknown values.
- [ ] 1.2 Convert `set-1-coverage.ron` to the typed form (splitting "A + B" families into tag lists, repairing the damaged entry near line 148), and verify all 204 entries load.
- [ ] 1.3 Redefine statuses as `Pending | Encoded | Verified`, re-classify all 204 cards (reconciling the 34 Pending in the triage list versus 0 in the matrix), and record any card that is not `Verified` as an open gap.

## 2. Enforcement

- [ ] 2.0 Derive Pending from `Unencoded` placeholders and reject higher claimed statuses, and verify a Verified entry on a card with a placeholder fails.

- [ ] 2.1 Add test-reference resolution by scanning test sources, and verify a deliberately wrong reference fails.
- [ ] 2.2 Un-ignore `set_one_completeness_reports_outstanding_gaps`, and verify it passes on current data.

## 3. Retire duplicates

- [ ] 3.1 Remove `set-1-triage.md`, `set-1-drafts.ron`, `set_one_drafts.rs` and its fixtures, and make CLI `triage` and `gaps` compute from the matrix.
- [ ] 3.2 Verify no script, test or CLI command still references the removed files.

## 4. Documentation and gate

- [ ] 4.1 Update `docs/set-01-scope.md` and `docs/testing.md` with the single-source workflow.
- [ ] 4.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
