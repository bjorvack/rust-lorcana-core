# Spec Delta

## ADDED Requirements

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
