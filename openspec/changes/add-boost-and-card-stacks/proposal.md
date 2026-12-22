# Proposal

## Why

Boost needs cards under cards. `docs/future-compatibility.md` already specifies the rules (CR 2.3.0 section 8.4) but no general stack model, evaluated cards-under reference, or facedown visibility exists; the parsed `CardsUnder` reference is rejected as unsupported.

## What Changes

- General ordered stack with faceup/facedown entries; top card supplies characteristics; atomic movement with the stack.
- Boost N: once per turn, put the deck top facedown under the card; not a play and not an activated ability instance; nobody may look at the card.
- Cards-under reference and count/stat values, stack-position and visibility query constraints.
- Effects that move or extract a card from under another (for example returning it to hand).

## Capabilities

### Modified Capabilities

- `runtime-state`: see the spec delta.

## Impact

Gates all Boost cards plus cards-under counts. Estimated: large; shares stack groundwork with Shift variants.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
