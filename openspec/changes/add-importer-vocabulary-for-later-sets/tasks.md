# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 `scripts/fetch-set-snapshot.sh` for every released set; commit snapshots with hashes.
- [ ] 2.2 `import-set --set N` (dry run) for every set; collect unknown keywords, classifications, kinds, and Shift wordings into one report.
- [ ] 2.3 Add classifications additively; map any keyword whose engine support exists; leave the rest as a named blocker for the other changes here.
- [ ] 2.4 `--write` all sets once the dry run is clean, producing catalogs, printings, and `Pending` coverage entries.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
