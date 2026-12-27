# Proposal

## Why

Set 3 encoding batch: activated abilities: payment reductions, deck-view, bounce. Cards: `lucky-dime`, `lythos-rock-titan`, `magica-de-spell-thieving-sorceress`, `mickey-mouse-trumpeter`, `patch-intimidating-pup`, `pluto-friendly-pooch`, `pongo-determined-father`.

## What Changes

- Encode 7 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
