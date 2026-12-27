# Proposal

## Why

The two dominant trigger shapes in the pending Sets 3/4 corpus are "When you play this character" followed by one clause (~28 abilities) and "Whenever this character quests" (~17). Encoding them by hand repeats template work the applier already proved on Sets 1/2.

## What Changes

- On-play(self) trigger templates with the clause families: draw N, discard N, deal N damage, banish, stat modifiers, deck-view (look/reveal top N), bounce, lore.
- On-quest trigger templates with the same clause families plus ready/exert with lockout riders.
- The Sets 1/2 oracle gate (re-derive and require equality) before any application.

## Capabilities

### Modified Capabilities

- card-import: the exact-match template catalog covers the on-play and on-quest trigger families with one-clause bodies.

## Impact

- crates/lorcana-cli/src/draft_templates.rs, crates/lorcana-cli/src/draft_apply.rs, docs/set-workflow.md, docs/set-expansion-plan.md.
