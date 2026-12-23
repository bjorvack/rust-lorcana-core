# Tasks

## 1. Scope

- [x] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
  See `docs/set-import-findings.md`: 165 findings across sets 3–14 (99
  Location, 32 Shift variants, 31 Boost, 3 research-data disagreements);
  Set 8 is clean.
- [x] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [x] 2.1 `scripts/fetch-set-snapshot.sh` for every released set; commit snapshots with hashes.
- [x] 2.2 `import-set --set N` (dry run) for every set; collect unknown keywords, classifications, kinds, and Shift wordings into one report.
- [x] 2.3 Add classifications additively; map any keyword whose engine support exists; leave the rest as a named blocker for the other changes here.
- [ ] 2.4 `--write` all sets once the dry run is clean, producing catalogs, printings, and `Pending` coverage entries.
  Deferred until `add-location-cards`, `add-shift-variants`, and
  `add-boost-and-card-stacks` land; `--write` correctly refuses sets with
  unsupported kinds rather than writing placeholders.

## 3. Verification

- [x] 3.1 Tests for every scenario in the spec delta.
- [x] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
