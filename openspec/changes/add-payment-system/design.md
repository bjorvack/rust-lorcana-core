# Design

## Context

The runtime state capability provides cards, resources, zones, events, and atomic transitions. This payment layer turns card-declared costs into valid plans and committed state changes. It must be independent of the specific turn action that requested payment.

## Goals / Non-Goals

**Goals:**

- Use one cost algebra for play costs, ability costs, embedded effect costs, additional turn-action costs, and keyword costs.
- Guarantee that failed payments leave no observable residue.
- Preserve cost-produced context for later effects, as required by several golden expression cases.
- Keep alternate costs extensible to later Shift variants and multi-character singing without changing the planner.

**Non-Goals:**

- Decide when a player may announce a play, quest, challenge, or ability; turn-action processes own that timing.
- Implement Sing Together, Boost, locations, multiplayer teammates, or later-set counters beyond the documented counter model.
- Build deck construction or payment policy configuration.

## Decisions

### Three-stage model

Keep `CostExpr`, the quoted cost, and the payment plan separate. Payment modifiers affect the quote; they do not rewrite what a card declares or prints.

*Alternative:* apply reductions directly to the card cost. Rejected because it loses printed-cost information and makes historical checks ambiguous.

### Planner as a transaction

The planner chooses a `OneOf` branch, flattens nested `All` nodes, gathers selections, reserves resources, determines a valid order, and applies the plan atomically. Events and bindings are emitted only after the whole plan succeeds.

*Alternative:* apply each obligation as it is selected. Rejected because a later failure would leave a partial exertion, discard, banish, or resource spend.

### Any-order obligations, ordered effects

`All` obligations are unordered, but an effect’s clauses remain ordered. A cost inside a `PayThen` effect gates only its dependent clause; independent clauses continue according to effect-resolution rules.

*Alternative:* treat every comma-separated clause as an unordered payment set. Rejected because it would erase the official distinction between sequential effects and costs.

### Play options are complete choices

Normal play, Shift, singing, and free play are separate options with requirements and costs. Shift is modeled with cost, target requirement, and additional behavior rather than a bare integer. Free play ignores other costs under the current rules baseline.

*Alternative:* encode Shift and singing as discounts on normal play. Rejected because later discard costs, classification targets, universal Shift, and multi-character singing would not fit.

### Payment records are first-class context

A completed plan produces a record with selected objects, operations, purpose, consumed resources, counters, source context, and generated bindings. Event queries can distinguish paying ink from removing counters for another purpose.

*Alternative:* infer context from resulting state. Rejected because state alone cannot preserve the purpose or the objects selected during payment.

## Risks / Trade-offs

- [Rollback complexity] → Reserve before mutate, use a transaction boundary, and test rollback for every atomic operation.
- [Cost-produced bindings leak hidden information] → Bind only information legitimately exposed to the relevant effect context; visibility remains a state/view concern.
- [Alternate-cost explosion] → Add new play options as typed variants with requirements, not ad hoc booleans.
- [Testing matrix is broad] → Implement the planner in layers and use the documented matrix as integration coverage after unit tests for each operation.
