# Spec Delta

## ADDED Requirements

### Requirement: Set 1 trigger event vocabulary
The system SHALL represent Set 1 trigger events for playing cards of configured kinds, classifications, printed names, or printed-cost bounds, and for cards being banished generally or in challenges, as typed event predicates rather than text parsing.

#### Scenario: Play-kind trigger matches the played card
- **WHEN** a trigger predicate is configured for playing a character, item, action, or configured subset of those cards
- **THEN** only matching play events create trigger opportunities

#### Scenario: Cost-filtered play trigger uses printed cost
- **WHEN** a trigger predicate requires a played character to have a configured printed-cost ceiling
- **THEN** a card qualifies or fails to qualify by its printed cost regardless of payment modifiers or whether it was played for free

#### Scenario: Challenge-banish trigger preserves provenance
- **WHEN** a character is banished in a challenge
- **THEN** a trigger predicate can distinguish that banishment from other banishments and expose the affected card and challenge participants through event provenance

#### Scenario: General banishment trigger matches configured scope
- **WHEN** a trigger predicate is configured for a card or character being banished with ownership, source, classification, or name filters
- **THEN** banishments from any legal cause matching those filters create trigger opportunities unless the predicate explicitly requires challenge provenance

### Requirement: Independent trigger clauses
The system SHALL represent multiple independent trigger clauses that share one effect as separate trigger opportunities, without requiring every listed condition to occur.

#### Scenario: Either trigger clause fires
- **WHEN** an ability is configured with one trigger for playing its source and another trigger for the source questing
- **THEN** either event independently creates a trigger opportunity for the shared effect

### Requirement: Challenge participant precision
The system SHALL represent challenge trigger and participant filters using the declared roles established during the Challenge Declaration step: challenging character, challenged object, challenging player, and challenged player.

#### Scenario: Defender-side challenge trigger matches
- **WHEN** a trigger is configured for the source character being challenged
- **THEN** it occurs when the source is chosen as the challenged object and not merely when the source challenges another object

#### Scenario: Challenger participant is referenceable
- **WHEN** an effect triggered by a challenge refers to the challenging character or challenging player
- **THEN** the reference resolves from challenge provenance independently of the source object's controller

### Requirement: Post-zone-change card references
The system SHALL represent references to cards that caused or were affected by a trigger even after those cards leave play, while preserving the distinction between the former in-play object and the card in its new zone.

#### Scenario: Banished triggering card can be returned
- **WHEN** a trigger refers to a character banished by the triggering event and an effect returns that card to a player's hand
- **THEN** the reference follows the card through the configured zone transition without treating it as the same in-play object

### Requirement: Source-aware static targets
The system SHALL provide a typed way for a static ability to target its own source object without matching same-name copies or parsing the source card's name.

#### Scenario: Two copies remain independent
- **WHEN** two copies of the same static-ability card are in play
- **THEN** each copy's source-aware modifier applies to its own object only and neither copy is modified by the other's source target

### Requirement: Cost-bounded card queries
The system SHALL support card-query constraints comparing configured printed-cost values so effects can select cards with cost at most, at least, equal to, or within configured bounds.

#### Scenario: Cost ceiling filters candidates
- **WHEN** an effect may choose a card with cost two or less
- **THEN** candidates with cost three or more are illegal while every otherwise matching card with cost two or less remains legal

#### Scenario: Payment does not rewrite cost
- **WHEN** a payment modifier reduces the amount paid for a card or a card is played for free
- **THEN** cost-based candidate filtering and cost-based trigger matching continue to use the card's printed cost

### Requirement: Generated ongoing operation vocabulary
The system SHALL represent payment modifiers, floating triggers, delayed triggers, continuous modifiers, applied modifiers, rule modifiers, and any later-discovered Set 1 replacement-shaped behavior as typed generated operations with explicit scope, duration, source, and provenance.

#### Scenario: Generated operation retains provenance
- **WHEN** an effect creates an ongoing operation that applies later in the turn or game
- **THEN** the operation carries typed source, controller, creation event, target scope, and duration information sufficient for later evaluation and audit

#### Scenario: Unsupported generated operation fails loudly
- **WHEN** a configured generated operation cannot be represented or evaluated
- **THEN** validation or resolution reports the unsupported primitive rather than silently treating the originating card text as absent

### Requirement: Rule modifier vocabulary
The system SHALL represent effects that permit or prevent questing, challenging, readying, or other rules-governed actions as typed rule modifiers rather than numeric characteristics or card-specific branches.

#### Scenario: Rule modifier carries target and duration
- **WHEN** an effect states that a character can't quest during a specified duration
- **THEN** the expression records the affected permission, target scope, condition, and duration in typed data

#### Scenario: Ready prevention is typed
- **WHEN** an effect states that characters don't ready at the start of their next turn
- **THEN** the expression records a typed readying prevention scoped to the affected objects and controller-aware duration

### Requirement: Relational legality limiter vocabulary
The system SHALL represent legality restrictions that depend on the relationship between a proposed actor and target, including challenge restrictions filtered by either participant's characteristics.

#### Scenario: Challenger cost restricts challenge target
- **WHEN** a static ability prevents characters with cost below a configured bound from challenging protected characters
- **THEN** the expression can evaluate the challenging character's printed cost against the declared challenged object before the challenge becomes legal

### Requirement: Owner-relative operation vocabulary
The system SHALL represent zone operations whose destination or ordering is relative to the affected card's owner rather than the effect controller.

#### Scenario: Shuffle into owner's deck
- **WHEN** an effect shuffles a card into its player's deck
- **THEN** the typed effect identifies the deck owner from the affected card rather than assuming the effect controller's deck

### Requirement: Additional ink permission vocabulary
The system SHALL represent effects that increase the number of cards a player may put into the inkwell through the normal inking turn action as typed permission adjustments with explicit scope, condition, and duration.

#### Scenario: Additional inking is separate from direct insertion
- **WHEN** an effect allows an additional card to be put into the inkwell during a turn
- **THEN** the expression distinguishes that turn-action allowance from an effect that directly moves a card into the inkwell

### Requirement: Movement state and reveal vocabulary
The system SHALL allow typed zone-movement effects to specify destination readiness or exertion where the destination supports it and to specify whether moved or selected cards are revealed, independently of destination visibility defaults.

#### Scenario: Exerted inkwell movement is explicit
- **WHEN** card text moves a card into the inkwell facedown and exerted
- **THEN** the effect vocabulary records both the facedown visibility and exerted state rather than relying on a card-specific exception

#### Scenario: Reveal is explicit
- **WHEN** card text reveals a card while moving it or as part of its selection
- **THEN** the typed effect records that reveal so public visibility can be derived without inferring it from the move destination alone
