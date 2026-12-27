# Proposal

## Why

Set 3 encoding batch: triggered: banish-by-strength, lore on events, challenge riders. Cards: `lyle-tiberius-rourke-cunning-mercenary`, `maleficent-mistress-of-all-evil`, `maui-soaring-demigod`, `milo-thatch-king-of-atlantis`, `peter-pan-lost-boy-leader`, `pua-potbellied-buddy`, `rufus-orphanage-cat`.

## What Changes

- Encode 7 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
