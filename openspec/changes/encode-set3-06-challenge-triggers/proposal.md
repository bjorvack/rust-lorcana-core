# Proposal

## Why

Set 3 encoding batch: on-banish-in-challenge and on-challenge triggers. Cards: `captain-hook-master-swordsman`, `peter-pan-pirates-bane`, `rafiki-mystical-fighter`, `scrooge-mcduck-richest-duck-in-the-world`, `simba-rightful-king`.

## What Changes

- Encode 5 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
