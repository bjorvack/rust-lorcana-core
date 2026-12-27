# Proposal

## Why

Set 4 encoding batch: on-play(self): draw riders, banish/bounce, keyword grants. Cards: `alma-madrigal-family-matriarch`, `belle-accomplished-mystic`, `belle-untrained-mystic`, `bruno-madrigal-out-of-the-shadows`, `cri-kee-lucky-cricket`, `diablo-maleficents-spy`, `dolores-madrigal-easy-listener`, `fortisphere`.

## What Changes

- Encode 8 Set 4 definitions with typed abilities (shared primitives only; no card-ID branches).
- Record any interpretation call in the coverage entry's `interpretation` field.
- Scenario-verify each card and flip its coverage entry to Verified.

## Capabilities

None: card data and behavior-test data only; no capability requirement changes.

## Impact

- cards/<id>.ron for each listed card, cards/sets/set-4-coverage.ron, cards/sets/set-4-behavior.ron, docs/set-4-status.md; untouched: crates/**.
