# Proposal

## Why

19 pending locations carry templated location abilities: lore-when-a-character-arrives, "whenever a character quests while here", move-cost reductions, and while-here statics. They await the location condition and move primitives (add-location-condition-primitives, add-location-move-primitives) before their wording can template.

## What Changes

- Location trigger templates keyed on arrival and while-here questing, expressed through the location primitives.
- Location static templates: move-cost reduction for matching characters, while-here stat modifiers.
- Depends on the location primitives landing first; the oracle gate covers the Sets 1/2 corpus plus Set 3's encoded locations.

## Capabilities

### Modified Capabilities

- card-import: the exact-match template catalog covers the recurring location ability families.

## Impact

- crates/lorcana-cli/src/draft_templates.rs, crates/lorcana-cli/src/draft_apply.rs, docs/set-workflow.md, docs/set-expansion-plan.md.
