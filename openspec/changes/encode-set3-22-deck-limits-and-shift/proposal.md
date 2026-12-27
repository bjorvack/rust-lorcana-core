# Proposal

## Why

Set 3 encoding batch: deck-construction copy limits and shift-related wording. Cards: `99-puppies`, `dalmatian-puppy-tail-wagger`, `mauis-fish-hook`, `morph-space-goo`. Depends on `add-deck-construction-copy-limits`.

## What Changes

- Encode 4 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
