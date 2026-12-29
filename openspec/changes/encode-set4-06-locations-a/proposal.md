# Proposal

## Why

Set 4 encoding batch: locations: quest-while-here lore, while-here statics. Cards: `atlantica-concert-hall`, `hidden-cove-tranquil-haven`, `snuggly-duckling-disreputable-pub`, `ursulas-lair-eye-of-the-storm`, `the-underworld-river-styx`, `winter-camp-medical-tent`. Depends on `extend-scenario-runner-for-locations`; at-location queries and conditions already landed with `add-location-cards`, so no new location-condition change is required.

## What Changes

- Encode 6 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
