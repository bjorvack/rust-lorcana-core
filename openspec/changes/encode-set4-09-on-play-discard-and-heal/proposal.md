# Proposal

## Why

Set 4 encoding batch: on-play(self): discard pushes, heal+draw, inkwell fills. Cards: `hans-noble-scoundrel`, `heihei-bumbling-rooster`, `hidden-inkcaster`, `jasmine-desert-warrior`, `julieta-madrigal-excellent-cook`, `megara-captivating-cynic`, `mrs-potts-enchanted-teapot`.

## What Changes

- Encode 7 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
