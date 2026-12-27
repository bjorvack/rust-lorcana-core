# Proposal

## Why

Set 4 encoding batch: on-play(self): deck-view, damage removal, lore, exert. Cards: `pascal-inquisitive-pet`, `pluto-rescue-dog`, `prince-phillip-vanquisher-of-foes`, `scuttle-expert-on-humans`, `sisu-empowered-sibling`, `the-fates-only-one-eye`, `yen-sid-powerful-sorcerer`.

## What Changes

- Encode 7 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
