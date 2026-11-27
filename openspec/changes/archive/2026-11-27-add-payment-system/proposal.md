# Proposal

## Why

Costs are an algebra, not a list of side effects. Playing cards, activated abilities, embedded effect costs, and keyword payments all need one model that can compose obligations, choose alternate costs, reserve resources, apply payments atomically, and expose cost-produced context. `docs/costs-and-payments.md` defines this model and the rollback rules needed to prevent partial payments.

## What Changes

- Add a `payments` capability for cost composition, payment quoting, payment planning, atomic application, rollback, payment records, and cost-produced bindings.
- Extend the runtime state with payment resources and provenance: ink card readiness, ink drop counters, cost exertion transitions, payment modifier storage, and payment provenance on events.
- Distinguish a card’s declared cost from the quoted cost after payment modifiers and the concrete plan selected to pay it.
- Support unordered `All` obligations and `OneOf` branch selection, including nested composition.
- Ensure payment modifiers do not rewrite printed or declared costs.
- Model alternate play options—normal cost, Shift, singing, and free play—as complete options rather than one undifferentiated cost.
- Apply `PayThen` semantics inside effects, including failure behavior for mandatory and optional clauses.
- Provide generic turn-action cost collection so card-specific cost checks are unnecessary.

## Capabilities

### New Capabilities

- `payments`: The cost algebra, payment planner, alternate play options, rollback semantics, and payment history used by cards and turn actions.

### Modified Capabilities

- `runtime-state`: Ink card readiness, ink drop counters, cost exertion transitions, payment modifier storage, and payment provenance on events.

## Impact

- Affects `crates/lorcana-core` and card-definition validation in `crates/lorcana-cards`.
- Extends runtime-state with payment resources, cost exertion transitions, payment modifiers, and payment provenance, and supplies payment context to expressions and effect resolution.
- Does not decide when a player may announce a play, quest, challenge, or ability; the turn-action processes own that timing.
- Does not implement Sing Together, Boost, locations, multiplayer teammates, or counter kinds beyond the two defined by the official rules.
