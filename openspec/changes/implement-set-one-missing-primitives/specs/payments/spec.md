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

### Requirement: Effect play payment mode
The system SHALL distinguish effect-initiated plays that require normal payment, permit an alternate cost, or grant free play, and SHALL plan each through the shared payment algebra.

#### Scenario: Free effect play strips ink obligations
- **WHEN** an effect instructs a player to play a card for free
- **THEN** the selected play does not pay its ink cost while any non-cost restrictions and additional mandatory costs still apply according to the free-play rules
