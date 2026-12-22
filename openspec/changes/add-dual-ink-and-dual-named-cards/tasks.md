# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 Validation, deck legality (every card ink must be in the deck inks), ink-based queries and "different ink types" counting accept multi-ink cards.
- [ ] 2.2 `also_named` names match "named X" filters, Shift same-name targets, and Duo Shift counting while the card stays one character and one stack entry.
- [ ] 2.3 Full name and copy limits derive from the printed name, never by parsing `&`.
- [ ] 2.4 Importer maps the research sources' multi-color and dual-name fields.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
