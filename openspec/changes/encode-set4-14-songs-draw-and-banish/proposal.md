# Proposal

## Why

Set 4 encoding batch: songs: draw, banish, exert/ready riders. Cards: `be-king-undisputed`, `dig-a-little-deeper`, `i-find-em-i-flatten-em`, `look-at-this-family`, `lost-in-the-woods`, `one-last-hope`.

## What Changes

- Encode 6 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
