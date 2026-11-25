# Spec Delta

## Purpose

Provides one composable cost model for card plays, activated abilities, embedded effect costs, and turn-action costs, with safe planning, atomic payment, rollback, and reusable payment context.

## ADDED Requirements

### Requirement: Composable cost algebra
The system SHALL represent costs as no-cost, unordered complete obligation sets, exclusive branches, and atomic payment operations such as ink, exert, discard, banish, move, counter removal, and lore loss.

#### Scenario: All obligations must be satisfied
- **WHEN** a cost contains multiple obligations under an unordered complete set
- **THEN** every obligation is paid in full and one payment cannot satisfy two separate obligations

#### Scenario: Exactly one branch is chosen
- **WHEN** a cost offers exclusive alternatives
- **THEN** exactly one complete branch is selected and paid, and unselected branches are not partially applied

#### Scenario: Nested composition validates
- **WHEN** complete obligation sets and exclusive branches are nested
- **THEN** the planner selects and flattens them according to their declared structure

### Requirement: Declaration, quote, and plan are distinct
The system SHALL distinguish a declared cost, the quoted cost after applicable payment modifiers, and the concrete payment plan, and SHALL not rewrite the declared cost when a modifier applies.

#### Scenario: Reduction does not change printed cost
- **WHEN** an external modifier reduces the amount actually paid
- **THEN** the card’s declared and printed cost remain unchanged and the payment record reflects both the quote and the reduction

#### Scenario: Plan records concrete resources
- **WHEN** a payment plan is completed
- **THEN** it records the selected cards, players, resources, counters, obligations, purpose, and source context

### Requirement: Atomic payment planning and rollback
The system SHALL select a legal branch, request required selections, determine a valid payment order, reserve resources, and apply the complete payment atomically. A failed payment SHALL leave no partial exertion, discard, banish, move, counter removal, resource spend, or event behind.

#### Scenario: Payment order does not change outcome
- **WHEN** obligations in an unordered complete set could be paid in more than one order
- **THEN** the resulting legal payment and committed state are equivalent

#### Scenario: Failed payment rolls back
- **WHEN** one obligation cannot be satisfied after another has been tentatively prepared
- **THEN** no resource is spent, no card remains discarded or exerted, and no payment event is committed

#### Scenario: Duplicate obligations are rejected
- **WHEN** one payment resource or action is required to satisfy two separate obligations
- **THEN** planning fails rather than allowing one payment to count twice

### Requirement: Cost-produced context
The system SHALL make completed payment records available to dependent effects and SHALL expose bindings for objects, names, resources, and payment purpose used during payment.

#### Scenario: Singers remain references
- **WHEN** characters exert as part of singing a song
- **THEN** later effects can refer to those characters through the completed payment context

#### Scenario: Cost-produced name drives a later query
- **WHEN** a payment reveals or selects a card name
- **THEN** a later effect can query by that name using the payment-produced binding

#### Scenario: Payment purpose is queryable
- **WHEN** an effect asks whether an ink resource was used to play a card or removed for another purpose
- **THEN** the payment history answers the question from recorded purpose and operations

### Requirement: Alternate play options
The system SHALL represent normal play, Shift, singing, and free play as distinct complete play options with their own costs and requirements, and a player SHALL choose one option rather than combining alternatives.

#### Scenario: Shift is not only an integer
- **WHEN** a Shift play option is selected
- **THEN** its cost, target requirements, and additional behavior are evaluated as a complete option rather than as a bare numeric discount

#### Scenario: Singing exerts an eligible character
- **WHEN** a song is played by singing
- **THEN** an eligible character is selected and exerted as part of the payment plan according to the singer’s effective singing cost

#### Scenario: Free play ignores other costs
- **WHEN** a card is played through a free-play option under the current rules baseline
- **THEN** no other cost or alternate cost is combined with it, and the payment record identifies the free-play purpose

### Requirement: Cost-gated effects
The system SHALL support a cost followed by a dependent effect during effect resolution, and SHALL not execute the dependent effect when the cost cannot be paid.

#### Scenario: Mandatory dependent effect is skipped on failure
- **WHEN** an effect requires a payment and the payment fails
- **THEN** the dependent effect does not occur, while independent clauses elsewhere in the ability still resolve where the rules allow

#### Scenario: Optional cost failure behaves like declining
- **WHEN** an optional cost-gated clause cannot be paid
- **THEN** its outcome is recorded as declined or unavailable rather than as a successful payment followed by an effect

### Requirement: Generic turn-action costs
The system SHALL allow additional costs to be attached to core turn actions and SHALL collect and validate them through the payment model rather than card-specific checks.

#### Scenario: Additional quest cost is generic
- **WHEN** an effect adds an additional cost to questing
- **THEN** the quest action collects and validates it through the same cost algebra without card-specific logic

#### Scenario: Additional play cost participates in planning
- **WHEN** playing a card includes an additional cost
- **THEN** it is planned together with the chosen play option and cannot be paid with resources already obligated elsewhere

### Requirement: Payment test coverage
The system SHALL be exercised by the documented payment matrix, including single and combined costs, nested composition, duplicate obligations, order independence, rollback, reductions, Shift, singing, free play, `PayThen`, bindings, and payment-purpose history.

#### Scenario: Payment matrix is complete
- **WHEN** the payment implementation is reviewed against `docs/costs-and-payments.md`
- **THEN** every documented matrix entry has at least one representative test or golden case citing an official card or rule
