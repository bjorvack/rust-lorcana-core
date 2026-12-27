# Proposal

## Why

Sets 3/4 add 20 songs and 20 actions whose effect lines repeat templated clauses: the sing static, deal/remove damage, bounce, look-at-top-N with a destination choice, and draw with riders. 38 cards encode mechanically once these exist.

## What Changes

- The song sing static template ("A character with cost N or more can exert to sing this song for free").
- Action/song effect templates: deal N damage (chosen or each opposing), remove up to N damage, return to hand, look at top N with hand/inkwell/bottom destinations, draw N with riders, opponent reveals-and-discards.
- The Sets 1/2 oracle gate before any application.

## Capabilities

### Modified Capabilities

- card-import: the exact-match template catalog covers the song static and the recurring action effect lines.

## Impact

- crates/lorcana-cli/src/draft_templates.rs, crates/lorcana-cli/src/draft_apply.rs, docs/set-workflow.md, docs/set-expansion-plan.md.
