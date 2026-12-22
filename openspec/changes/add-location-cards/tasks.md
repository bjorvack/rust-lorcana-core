# Tasks

## 1. Scope

- [ ] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [ ] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [ ] 2.1 Location kind with move cost, willpower, lore, damage tracking, and location-only abilities.
- [ ] 2.2 Move-character-to-location action with cost, one location per character, leaving play clears the location relation.
- [ ] 2.3 Location lore gain at the start of the controller's turn and banish at willpower damage.
- [ ] 2.4 Queries and conditions: "at a location", "at this location", chosen location, "while here".
- [ ] 2.5 Challenge rules for locations (CR location sections) and play/zone handling as non-character permanent.

## 3. Verification

- [ ] 3.1 Tests for every scenario in the spec delta.
- [ ] 3.2 Update the relevant design documents and run `./scripts/check.sh`.
