# Proposal

## Why

`CardKind::Location` is a placeholder that validation rejects. Locations appear in many later sets and gate every location card and every "at a location" wording.

## What Changes

- Location kind with move cost, willpower, lore, damage tracking, and location-only abilities.
- Move-character-to-location action with cost, one location per character, leaving play clears the location relation.
- Location lore gain at the start of the controller's turn and banish at willpower damage.
- Queries and conditions: "at a location", "at this location", chosen location, "while here".
- Challenge rules for locations (CR location sections) and play/zone handling as non-character permanent.

## Capabilities

### Modified Capabilities

- `card-catalog`: see the spec delta.

## Impact

Locations are the biggest single mechanic gap. Estimated: large; new state, turn action, cost, queries, trigger/condition vocabulary.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
