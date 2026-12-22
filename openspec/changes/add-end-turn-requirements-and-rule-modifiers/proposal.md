# Proposal

## Why

Reckless is a one-off flag. Later cards force quests or challenges, change the lore needed to win, or adjust deck building. Those need general mechanisms (see `docs/future-compatibility.md`).

## What Changes

- General end-turn requirements ("must quest or challenge each turn if able") replacing Reckless-only flags without changing Reckless behavior.
- Per-player lore win threshold derived from rule modifiers (for example opponents need 25 lore) with the revert-on-leave question verified against current rules.
- Definition-authored deck modifications: `deck_modifications` on `CardDefinition`, replacing the external `FormatRules::card_modifications` map.

## Capabilities

### Modified Capabilities

- `runtime-state`: see the spec delta.

## Impact

Estimated: small to medium; each item is isolated.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
