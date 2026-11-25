# Proposal

## Why

Costs are an algebra, not a list of side effects. Playing cards, activated abilities, embedded effect costs, and keyword payments all need one model that can compose obligations, choose alternate costs, reserve resources, apply payments atomically, and expose cost-produced context. `docs/costs-and-payments.md` defines this model and the rollback rules needed to prevent partial payments.

## What Changes

- Add a `payments` capability for cost composition, payment quoting, payment planning, atomic application, rollback, payment records, and cost-produced bindings.
- Distinguish a card’s declared cost from the quoted cost after modifiers and the concrete plan selected to pay it.
- Support unordered `All` obligations and `OneOf` branch selection, including nested composition.
- Ensure payment modifiers do not rewrite printed or declared costs.
- Model alternate play options—normal cost, Shift, singing, and free play—as complete options rather than one undifferentiated cost.
- Apply `PayThen` semantics inside effects, including failure behavior for mandatory and optional clauses.
- Provide generic turn-action cost collection so card-specific cost checks are unnecessary.

## Capabilities

### New Capabilities

- `payments`: The cost algebra, payment planner, alternate play options, rollback semantics, and payment history used by cards and turn actions.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-core` and card-definition validation in `crates/lorcana-cards`.
- Consumes runtime-state resources and event provenance, and supplies payment context to expressions and effect resolution.
- Does not implement the full play-card, activated-ability, quest, or challenge processes; `add-turn-actions` owns those processes.
- Does not implement later-set mechanics such as Sing Together, Boost, locations, or multiplayer payment teams.
