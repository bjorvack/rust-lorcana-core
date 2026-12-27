# Proposal

## Why

Set 3 encoding batch: locations: move-cost reductions and character-location interactions. Cards: `jim-hawkins-space-traveler`, `magic-carpet-flying-rug`, `map-of-treasure-planet`, `moana-born-leader`, `rls-legacy-solar-galleon`, `shenzi-hyena-pack-leader`, `the-sorcerers-tower-wondrous-workspace`, `wildcats-wrench`. Depends on `extend-scenario-runner-for-locations`, `add-location-move-primitives`.

## What Changes

- Encode 8 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
