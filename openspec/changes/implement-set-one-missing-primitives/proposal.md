# Proposal

## Why

Set 1 authoring is now blocked less by card data than by missing general engine primitives. The remaining cards require capabilities such as additional trigger events, static-ability evaluation, effect-created payment modifiers, playing cards during resolution, object-aware durations, cost-bounded queries, exerted inkwell movement, and richer reveal semantics; without them, cards either remain pending or would be encoded as silent approximations.

Rules research against Comprehensive Rules 2.3.0 exposed additional blockers not fully represented in the original plan: name/classification/cost-filtered play triggers, general banishment triggers, challenge-declared participant precision, post-zone-change references, generated rule modifiers, relational challenge limiters, static and self-referential payment modifiers, additional-ink permissions, and owner-relative deck operations. These must be modeled as general rules concepts, not as card-shaped exceptions.

## What Changes

- Extend the typed expression vocabulary with the missing Set 1 primitive families: additional trigger events, source-aware static targets, cost-bounded card queries, effect-created payment modifiers, effect-initiated card plays, floating and delayed triggers, object-aware durations, generated rule modifiers, relational legality limiters, post-zone-change references, additional-ink permissions, owner-relative zone operations, exerted inkwell movement, and reveal-aware zone movement.
- Implement resolution and runtime-state support for those primitives using general semantics only; no card-ID branches.
- Model card cost and amount paid as distinct concepts. Cost filters and cost-filtered triggers read the printed cost; payment modifiers affect only the amount paid, as required by Comprehensive Rules 1.5.4, 4.3.5, and 4.3.6.
- Model legality prevention and permission according to the official legality seams: quest declaration in CR 4.5.1.2, challenge requirements and limiters in CR 4.6.4.3, the Start-of-Turn ready step, and prevention superseding permission in CR 1.2.2.
- Distinguish applied static effects from continuous static effects using CR 6.4.2.1-6.4.2.3, including object/controller-aware durations such as “during their next turn.”
- Add regression tests for each primitive family before using it to complete blocked Set 1 cards.
- Update design documentation and the primitive inventory so the card generator can use the new vocabulary without runtime text parsing.
- Keep unsupported behavior failing loudly when a primitive is still unavailable.

## Capabilities

### New Capabilities

None. The work completes and extends existing engine capabilities rather than introducing a separately owned capability.

### Modified Capabilities

- `expression-language`: add requirements for typed trigger predicates, participant references, cost/name/classification filters, rule modifiers, relational limiters, generated operations, post-zone-change references, owner-relative operations, durations, queries, and effect vocabulary needed by Set 1.
- `effect-resolution`: add requirements for resolving effect-initiated plays, generated payment modifiers, floating and delayed triggers, reveal-aware movement, generated rule modifiers, owner-relative movement, and object/controller-aware duration expiry.
- `runtime-state`: add requirements for generated-effect lifetime, applied-versus-continuous modifier evaluation, source-aware continuous modifiers, rule-modifier evaluation state, post-zone-change provenance, additional-ink allowance tracking, exerted inkwell state transitions, and visibility/reveal provenance needed by the new primitives.
- `payments`: add requirements for applying payment modifiers created during effect resolution, static and self-referential payment modifiers, and effect-initiated play payment behavior.

## Impact

- Affected code: expression types and validation, semantic analysis, payment quoting/planning, static modifier calculation, trigger matching, effect resolution, zone movement and visibility, turn-action/nested-action integration, primitive inventory tooling, tests, and design docs.
- No external API or dependency changes are expected.
- Card data may use the new primitives only after each family has regression coverage; this change does not itself claim completion of remaining Set 1 card behavior tests.
- No general replacement-effect primitive is currently required by the 35 remaining Pending Set 1 cards. The vague conditional-banishment/replacement catch-all is narrowed to verifying concrete remaining gaps and preserving loud failure for unsupported wording.
