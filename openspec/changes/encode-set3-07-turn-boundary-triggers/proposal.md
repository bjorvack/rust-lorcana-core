# Proposal

## Why

Set 3 encoding batch: start-of-turn and end-of-turn triggers. Cards: `gustav-the-giant-terror-of-the-kingdom`, `maui-whale`, `pluto-determined-defender`, `the-queens-castle-mirror-chamber`, `bernard-brand-new-agent`, `mr-smee-bumbling-mate`.

## What Changes

- Encode 6 Set 3 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-3-coverage.ron, cards/sets/set-3-behavior.ron, docs/set-3-status.md; untouched: crates/**.
