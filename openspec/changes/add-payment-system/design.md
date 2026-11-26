# Design

## Context

The runtime state capability provides cards, zones, visibility, events, and atomic transitions, but no payment resources yet: inkwell card instances have no readiness state, ink drop counters do not exist, and events carry only a payment identifier. This change adds those state extensions alongside the payment layer, which turns card-declared costs into valid plans and committed state changes and must stay independent of the specific turn action that requested payment.

The Comprehensive Rules fix several model choices: ink is paid by exerting ready ink cards, removing ink drop counters, or a combination [CR 4.3.2.4]; a cost cannot change but payment modifiers adjust the total paid [CR 1.5.4]; and an illegal action is undone with all payments undone [CR 1.7.6].

## Goals / Non-Goals

**Goals:**

- Use one cost algebra for play costs, ability costs, embedded effect costs, additional turn-action costs, and keyword costs.
- Guarantee that failed payments leave no observable residue.
- Preserve cost-produced context for later effects, as required by several golden expression cases.
- Keep alternate costs extensible to later Shift variants and multi-character singing without changing the planner.

**Non-Goals:**

- Decide when a player may announce a play, quest, challenge, or ability; turn-action processes own that timing.
- Implement Sing Together, Boost, locations, multiplayer teammates, or counter kinds beyond the two the official rules define.
- Build deck construction or payment policy configuration.

## Decisions

### Three-stage model

Keep `CostExpr`, the quoted cost, and the payment plan separate. Payment modifiers affect the quote; they do not rewrite what a card declares or prints. This is the official distinction between a cost and payment modifiers [CR 1.5.4], with the total cost being the ink or alternate cost plus modifiers [CR 4.3.2.3].

*Alternative:* apply reductions directly to the card cost. Rejected because it loses printed-cost information and makes historical checks ambiguous.

### Ink is paid by exerting ink cards or removing ink drop counters

Paying ink exerts ready ink cards, removes ink drop counters, or combines the two. Exerted ink cards stay in the inkwell until the Ready step readies them [CR 7.5.2, CR 3.2.1.1]; ink drop counters are counters held in the Inkwell and consumed when removed [CR 1.13.1.2]. Available ink is ready ink cards plus removable ink drop counters, with no separate spent-ink ledger.

*Alternative:* a per-player spent-ink counter. Rejected because readiness is per card, the Ready step readies all ink at once, and a failed payment must un-exert exactly the ink it tentatively spent [CR 1.7.7].

### Counters are limited to the two official kinds

The rules define exactly two counter kinds: damage counters and ink drop counters [CR 1.13.1]. `RemoveCounters` validates against these kinds and fails loudly on anything else until official rules introduce another kind.

*Alternative:* a generic counter store. Rejected because no official mechanic needs one yet and premature generality would blur the documented counter model.

### Payment modifiers are stored, floating state

A payment modifier carries its source, scope, duration, and whether it is self-referential. Quoting adds modifiers to the declared cost without rewriting it. Modifiers apply to alternate-cost plays, including free play, and are consumed by that play [CR 4.3.6]. Singer-style effects change how a cost is paid, not the card's ink cost [CR 4.3.5], and combine with Singer to form the effective singing cost [CR 8.11.3].

*Alternative:* infer reductions from resulting state. Rejected because state alone cannot preserve the modifier's source, duration, or self-referential scope.

### Planner as a transaction

The planner chooses a `OneOf` branch, flattens nested `All` nodes, gathers selections, reserves resources, determines a valid order, and applies the plan atomically. Events and bindings are emitted only after the whole plan succeeds. This mirrors the official undo rules: an illegal action is undone and all payments are undone [CR 1.7.6], and a failed ink payment readies the ink it exerted [CR 1.7.7]. Irreversible operations such as reveals are committed only after success [CR 1.7.6.2].

*Alternative:* apply each obligation as it is selected. Rejected because a later failure would leave a partial exertion, discard, banish, or resource spend.

### Any-order obligations, ordered effects

`All` obligations are unordered, but an effect’s clauses remain ordered. A cost inside a `PayThen` effect gates only its dependent clause; independent clauses continue according to effect-resolution rules. Action costs may be paid in any order [CR 4.3.2.4], while requirement ink inside an effect is paid before the dependent selection is checked [CR 6.7.3.1–6.7.3.3].

*Alternative:* treat every comma-separated clause as an unordered payment set. Rejected because it would erase the official distinction between sequential effects and costs.

### Exert eligibility is supplied by the paying context

Exerting always requires a ready card. Whether drying also blocks the exert depends on the paying context: activated abilities and singing require a dry character [CR 1.7.5, CR 3.2.2.1, CR 4.4.2.1], while the same exert primitive inside an effect does not. The planner accepts eligibility as input instead of hard-coding turn-action rules.

*Alternative:* encode drying inside the planner. Rejected because turn actions own their legality checks and future contexts may define different eligibility.

### Play options are complete choices

Normal play, Shift, singing, and free play are separate options with requirements and costs. Shift is modeled with cost, target requirement, and additional behavior—state inheritance and retained damage [CR 8.10.2–8.10.6]—rather than a bare integer. Free play ignores all costs and excludes other alternate costs [CR 1.5.5.3, CR 6.1.7], while free ability use ignores all costs except exert [CR 1.5.5.4]. A player chooses exactly one option [CR 4.3.2.2].

*Alternative:* encode Shift and singing as discounts on normal play. Rejected because later discard costs, classification targets, universal Shift, and multi-character singing would not fit.

### Payment records are first-class context

A completed plan produces a record with selected objects, operations, purpose, consumed resources, counters, source context, and generated bindings. Event queries can distinguish paying ink from removing ink drop counters for another purpose, which card text relies on.

*Alternative:* infer context from resulting state. Rejected because state alone cannot preserve the purpose or the objects selected during payment.

### Selections and continuations are a seam, not the resolution engine

The planner requests player selections through a minimal choice-source interface and exposes `PayThen` as a cost-plus-continuation hook with official failure semantics [CR 1.7.7, CR 6.1.5.1]. Effect-resolution later formalizes continuations, choices, and barriers on top of this seam without replacing it.

*Alternative:* wait for effect-resolution. Rejected because quoting, singing, and `PayThen` verification need selections and gated execution now.

## Risks / Trade-offs

- [Rollback complexity] → Reserve before mutate, use a transaction boundary, and test rollback for every atomic operation, including un-exerting tentatively spent ink.
- [Cost-produced bindings leak hidden information] → Bind only information legitimately exposed to the relevant effect context; visibility remains a state/view concern.
- [Alternate-cost explosion] → Add new play options as typed variants with requirements, not ad hoc booleans; Duo and Combo Shift will need multi-target support.
- [Testing matrix is broad] → Implement the planner in layers and use the documented matrix as integration coverage after unit tests for each operation.
