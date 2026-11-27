# Design

## Context

Turn actions and resolution already provide challenge, play, readying, duration, target-choice, and payment behavior. This change adds the First Chapter keyword layer as rule modifiers and alternate-cost behavior over those primitives.

## Goals / Non-Goals

**Goals:**

- Implement all nine Set 1 keywords without card-ID branches.
- Keep later keyword extensibility by using typed instances and explicit hooks.
- Test keyword interactions early, before encoding all 204 cards.

**Non-Goals:**

- Implement Sing Together, Boost, later Shift variants, multi-ink, or ink-drop counters.
- Add locations or character movement.
- Encode every Set 1 card; that is the card-content change.
- Parse keyword text from the printed card text field.

## Decisions

### Keywords are rule modifiers

A keyword grants typed permissions, restrictions, stat changes, alternate costs, or triggered behavior through explicit hooks. The core rules do not inspect card names or IDs.

*Alternative:* implement keywords as special cases inside challenge or play code. Rejected because later keywords would require editing core branches.

### Shift remains a complete play option

Set 1 Shift uses an ink cost and same-name character target, but the model keeps cost, target requirement, and additional behavior separate so later variants are additive.

*Alternative:* store Shift as an integer. Rejected because it cannot express discard costs, classification or universal targets, Duo Shift, or temporary behavior.

### Singer is a payment modifier

Singer changes the effective cost of singing, while singing is the alternate play option that exerts the selected character. The completed payment record exposes the singer for later effects.

*Alternative:* make Singer a special play pathway. Rejected because it would duplicate payment planning and lose payment context.

### Support resolves once

Support calculates and stores its amount at resolution. Target eligibility uses current applicable strength at that point, and later source changes do not rewrite the stored amount.

*Alternative:* continuously recompute Support. Rejected because it contradicts the documented resolved-once category.

### Non-numeric keywords do not stack

Duplicate grants are deduplicated by keyword type at grant time: the
instance with the statically longer duration applies and the other ceases
to exist, exactly as CR 8.1.2 describes. Duration comparison is a
documented partial order over the Set 1 durations; equal or incomparable
durations keep the incumbent grant. Numeric keywords such as Challenger
retain their parameter and scoped application.

*Alternative:* stack every duplicate grant. Rejected because current rules explicitly prevent non-`+N` keyword stacking.

## Risks / Trade-offs

- [Keyword hooks proliferate] → Keep the hook set limited to documented interaction points and add new hooks only when an official mechanic requires them.
- [Challenge rules can be subtle] → Use official card examples and interaction tests for Bodyguard, Evasive, Reckless, and Rush.
- [Support target eligibility depends on modifier timing] → Test after modifiers are applied and before triggers resolve, and cite the golden case.
- [Shift state inheritance can regress] → Cover exerted, drying, damage, and whole-stack movement scenarios in integration tests.
