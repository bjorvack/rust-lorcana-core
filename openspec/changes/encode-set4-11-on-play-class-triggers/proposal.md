# Proposal

## Why

Set 4 encoding batch: on-play(class) triggers: actions, songs, Shift plays. Cards: `ariel-determined-mermaid`, `ariel-sonic-warrior`, `golden-harp-enchanter-of-the-land`, `goofy-musketeer-swordsman`, `magic-broom-illuminary-keeper`, `megara-liberated-one`, `noi-acrobatic-baby`.

## What Changes

- Encode 7 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
