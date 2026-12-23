# Tasks

## 1. Scope

- [x] 1.1 Confirm which cards in the pinned snapshots need this, with counts.
- [x] 1.2 Write `design.md` against the Comprehensive Rules 2.3.0 sections.

## 2. Implementation

- [x] 2.1 Location kind with move cost, willpower, lore, damage tracking, and location-only abilities.
- [x] 2.2 Move-character-to-location action with cost, one location per character, leaving play clears the location relation.
- [x] 2.3 Location lore gain at the start of the controller's turn and banish at willpower damage.
- [x] 2.4 Queries and conditions: "at a location", "at this location", chosen location, "while here".
- [x] 2.5 Challenge rules for locations (CR location sections) and play/zone handling as non-character permanent.

## 3. Verification

- [x] 3.1 Tests for every scenario in the spec delta.
- [x] 3.2 Update the relevant design documents and run `./scripts/check.sh`.