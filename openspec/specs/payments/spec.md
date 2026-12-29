# payments Specification

## Purpose
Provides one composable cost model for card plays, activated abilities, embedded effect costs, and turn-action costs, with safe planning, atomic payment, rollback, and reusable payment context.

## Requirements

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

### Requirement: Ink payment resources
The system SHALL pay ink obligations by exerting ready ink cards, removing ink drop counters, or a combination of the two, and SHALL keep exerted ink cards in the inkwell until they are readied again.

#### Scenario: Ink is paid with a combination
- **WHEN** an ink obligation exceeds the number of ready ink cards but ink drop counters make up the difference
- **THEN** the plan exerts ready ink cards, removes ink drop counters, and the combined total satisfies the obligation exactly

#### Scenario: Exerted ink stays in the inkwell
- **WHEN** ink cards are exerted to pay a cost
- **THEN** the cards remain in the inkwell, exerted, and do not count as available ink until readied

### Requirement: Declaration, quote, and plan are distinct
The system SHALL distinguish a declared cost, the quoted cost after applicable payment modifiers, and the concrete payment plan, and SHALL not rewrite the declared cost when a modifier applies.

#### Scenario: Reduction does not change printed cost
- **WHEN** an external modifier reduces the amount actually paid
- **THEN** the card’s declared and printed cost remain unchanged and the payment record reflects both the quote and the reduction

#### Scenario: Modifier survives an alternate-cost play
- **WHEN** a payment modifier applies to the next card played and the player pays an alternate cost, including free play
- **THEN** the modifier is included in the quote, recorded in the payment record, and consumed even though the reduced amount may not be paid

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

#### Scenario: Exert eligibility follows the paying context
- **WHEN** a cost exerts a character to activate an ability or sing a song
- **THEN** only ready and dry characters are eligible selections and an ineligible character cannot be planned

#### Scenario: Requirement ink is paid before dependent choices
- **WHEN** a requirement combines an ink cost with a selection
- **THEN** the ink is paid as part of the requirement before the selection is made and checked against its limiters

### Requirement: Cost-produced context
The system SHALL make completed payment records available to dependent effects and SHALL expose bindings for objects, names, resources, and payment purpose used during payment.

#### Scenario: Singers remain references
- **WHEN** characters exert as part of singing a song
- **THEN** later effects can refer to those characters through the completed payment context

#### Scenario: Cost-produced name drives a later query
- **WHEN** a payment reveals or selects a card name
- **THEN** a later effect can query by that name using the payment-produced binding

#### Scenario: Payment purpose is queryable
- **WHEN** an effect asks whether an ink drop counter was used to play a card or removed for another purpose
- **THEN** the payment history answers the question from recorded purpose and operations

#### Scenario: Ink cards and ink drop counters are distinguishable
- **WHEN** a payment record is queried about the resources it consumed
- **THEN** exerted ink cards and removed ink drop counters appear as separate recorded operations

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

#### Scenario: Free ability use still exerts
- **WHEN** an effect allows an activated ability to be used for free
- **THEN** ink and other costs are ignored, but the ability’s exert cost, if any, is still paid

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
The system SHALL be exercised by the documented payment matrix, including single and combined costs, ink paid through exerted ink cards and removed ink drop counters, nested composition, duplicate obligations, order independence, rollback, reductions, Shift, singing, free play, free ability use, exert eligibility, `PayThen`, bindings, and payment-purpose history.

#### Scenario: Payment matrix is complete
- **WHEN** the payment implementation is reviewed against `docs/costs-and-payments.md`
- **THEN** every documented matrix entry has at least one representative test or golden case citing an official card or rule

### Requirement: Runtime-created payment modifiers
The system SHALL accept payment modifiers created during effect resolution, evaluate their eligibility when quoting later costs, consume or expire them according to their typed duration, and preserve payment provenance.

#### Scenario: Modifier consumed by matching free play
- **WHEN** a reduction modifier applies to the next matching play and that play is made for free
- **THEN** the modifier is consumed even though no reduced ink amount is paid, as required by the payment rules

#### Scenario: Nonmatching play leaves modifier available
- **WHEN** a card outside a payment modifier's typed scope is played
- **THEN** that play does not consume the modifier and a later matching play can still use it before expiry

### Requirement: Static payment modifiers
The system SHALL evaluate continuous non-self-referential payment modifiers while their source remains in play and their typed condition remains true.

#### Scenario: Source-dependent discount ends with source
- **WHEN** a continuous payment modifier reduces the amount paid for a configured card scope while its source is in play and the source leaves play
- **THEN** later plays no longer receive that reduction

#### Scenario: Conditional discount recalculates
- **WHEN** a continuous payment modifier has a state condition and that condition changes
- **THEN** cost quotation immediately includes or excludes the reduction according to the current state

### Requirement: Self-referential payment modifiers
The system SHALL evaluate self-referential payment modifiers while the card they are printed on is in the configured non-Play zone and apply them only to playing that card.

#### Scenario: Self-referential discount applies only to its own card
- **WHEN** a card has a conditional self-referential payment reduction in hand
- **THEN** playing that card can quote the reduction while playing a different matching card cannot use it

### Requirement: Payment modifiers do not alter cost
The system SHALL treat payment modifiers as adjustments to the amount paid and SHALL preserve the card's declared cost for cost filtering, trigger matching, and other rules checks.

#### Scenario: Reduced play does not lower printed cost
- **WHEN** a card with printed cost three is played for two ink because of a payment reduction and a trigger checks whether a character with cost two or less was played
- **THEN** the trigger does not match that played character

### Requirement: Effect play payment mode
The system SHALL distinguish effect-initiated plays that require normal payment, permit an alternate cost, or grant free play, and SHALL plan each through the shared payment algebra.

#### Scenario: Free effect play strips ink obligations
- **WHEN** an effect instructs a player to play a card for free
- **THEN** the selected play does not pay its ink cost while any non-cost restrictions and additional mandatory costs still apply according to the free-play rules

### Requirement: Conditional payment reductions
The system SHALL let a created payment reduction carry a condition, and the reduction SHALL apply only while the condition holds, expiring without effect otherwise.

#### Scenario: The reduction applies under its condition
- **WHEN** a player would pay for a matching card and the reduction's condition holds
- **THEN** the payment plan applies the reduction

#### Scenario: The condition stops holding
- **WHEN** the reduction's condition no longer holds
- **THEN** the reduction applies no discount and expires per its duration

### Requirement: Inkability reads hand modifiers

The system SHALL evaluate hand inkability modifiers in the ink action's legality check. Ink-cost planning has no hand-inkability read: an ink obligation is paid by exerting ready inkwell cards, which are inkable by construction (CR 4.3.2.4), so hand cards — inkable or not — are never payment candidates.

#### Scenario: Ink action reads modified hand cards
- **WHEN** the ink action checks a hand card's inkability
- **THEN** a card under an any-ink modifier counts as inkable while the modifier holds

#### Scenario: Ink obligations are paid from the inkwell
- **WHEN** the payment planner proposes ink candidates for an ink obligation
- **THEN** only ready inkwell cards are offered, even while a hand card counts as inkable

### Requirement: Bound banish payments record last-known detail
The system SHALL allow a banish cost to record the cards it banished under a
named payment binding together with the characteristics those cards had just
before the payment moved them out of play (CR 6.7.7), and a dependent effect's
characteristic read on that payment SHALL answer from the recorded detail.

#### Scenario: The paid card's last-known strength drives the comparison
- **WHEN** an effect pays a bound banish cost on a character whose strength
  was modified while it was in play, and the dependent clause compares against
  the paid card's strength
- **THEN** the comparison reads the strength the card had just before it left
  play, including the modification, not the printed value

#### Scenario: A read of an unrecorded characteristic fails loudly
- **WHEN** a dependent effect reads a characteristic the paid card's kind does
  not carry, or a payment name the cost never declared
- **THEN** resolution fails with a typed error instead of a default value

#### Scenario: A bound banish selection must draw from play
- **WHEN** a bound banish cost selects from a zone other than play
- **THEN** validation rejects the definition, because last-known detail exists
  only for cards that were in play

#### Scenario: Unpayable bound banish skips the dependent clause
- **WHEN** the bound banish selection has no candidates, so the cost cannot be
  paid
- **THEN** the dependent clause is skipped, the unpayable cost is recorded as
  a failure, and later independent clauses still resolve (CR 6.1.5.1)
