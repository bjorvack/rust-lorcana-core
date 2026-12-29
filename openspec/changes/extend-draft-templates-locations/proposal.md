# Proposal

## Why

19 pending locations carry templated location abilities: lore-when-a-character-arrives, "whenever a character quests while here", move-cost reductions, and while-here statics. Their condition and move vocabulary has landed with `add-location-cards` and `add-location-move-primitives`; the remaining work is precedent-bound template coverage and scenario evidence, not another primitive change.

## What Changes

- Location trigger templates keyed on arrival and while-here questing, expressed through the location primitives.
- Location static templates: move-cost reduction for matching characters, while-here stat modifiers.
- Use the landed location primitives; the oracle gate covers the Sets 1/2 corpus plus Set 3's encoded locations, and `extend-scenario-runner-for-locations` supplies declarative location evidence where required.

## Capabilities

### Modified Capabilities

- card-import: the exact-match template catalog covers the recurring location ability families.

## Impact

- crates/lorcana-cli/src/draft_templates.rs, crates/lorcana-cli/src/draft_apply.rs, docs/set-workflow.md, docs/set-expansion-plan.md.
