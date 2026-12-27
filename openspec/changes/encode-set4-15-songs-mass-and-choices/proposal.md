# Proposal

## Why

Set 4 encoding batch: songs: mass damage, bounce, draw-5, lore push. Cards: `poor-unfortunate-souls`, `second-star-to-the-right`, `the-mob-song`, `treasures-untold`, `under-the-sea`, `we-dont-talk-about-bruno`.

## What Changes

- Encode 6 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
