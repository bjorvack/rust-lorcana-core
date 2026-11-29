# Proposal

## Why

Set 1 authoring is now blocked less by card data than by missing general engine primitives. The remaining cards require capabilities such as additional trigger events, static-ability evaluation, effect-created payment modifiers, playing cards during resolution, object-aware durations, cost-bounded queries, exerted inkwell movement, and richer reveal semantics; without them, cards either remain pending or would be encoded as silent approximations.

## What Changes

- Extend the typed expression vocabulary with the missing Set 1 primitive families: additional trigger events, source-aware static targets, cost-bounded card queries, effect-created payment modifiers, effect-initiated card plays, floating and delayed triggers, object-aware durations, exerted inkwell movement, and reveal-aware zone movement.
- Implement resolution and runtime-state support for those primitives using general semantics only; no card-ID branches.
- Add regression tests for each primitive family before using it to complete blocked Set 1 cards.
- Update design documentation and the primitive inventory so the card generator can use the new vocabulary without runtime text parsing.
- Keep unsupported behavior failing loudly when a primitive is still unavailable.

## Capabilities

### New Capabilities

None. The work completes and extends existing engine capabilities rather than introducing a separately owned capability.

### Modified Capabilities

- `expression-language`: add requirements for the missing typed trigger, query, value, duration, and effect vocabulary needed by Set 1.
- `effect-resolution`: add requirements for resolving effect-initiated plays, generated payment modifiers, floating and delayed triggers, reveal-aware movement, and object-aware duration expiry.
- `runtime-state`: add requirements for generated-effect lifetime, source-aware continuous modifiers, exerted inkwell state transitions, and visibility/reveal provenance needed by the new primitives.
- `payments`: add requirements for applying payment modifiers created during effect resolution and for effect-initiated play payment behavior.

## Impact

- Affected code: expression types and validation, semantic analysis, payment quoting/planning, static modifier calculation, trigger matching, effect resolution, zone movement and visibility, turn-action/nested-action integration, primitive inventory tooling, tests, and design docs.
- No external API or dependency changes are expected.
- Card data may use the new primitives only after each family has regression coverage; this change does not itself claim completion of remaining Set 1 card behavior tests.
