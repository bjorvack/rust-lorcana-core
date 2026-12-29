# Proposal

## Why

Set 3 encoding batch: locations: arrival lore, while-here statics, quest-while-here triggers. Cards: `fang-river-city`, `jolly-roger-hooks-ship`, `kuzcos-palace-home-of-the-emperor`, `magic-broom-the-big-sweeper`, `motunui-island-paradise`, `pride-lands-pride-rock`, `the-bayou-mysterious-swamp`, `treasure-guardian-protector-of-the-cave`. Depends on `extend-scenario-runner-for-locations`; at-location queries and conditions already landed with `add-location-cards`, so no new location-condition change is required.

## What Changes

- Encode 8 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
