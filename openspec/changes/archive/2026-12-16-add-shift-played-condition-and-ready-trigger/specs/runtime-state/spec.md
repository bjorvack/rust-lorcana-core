# Spec Delta

## MODIFIED Requirements

### Requirement: Event provenance
The system SHALL record game occurrences with event identity, kind, source, cause, controller, affected cards and players, origin and destination, action or ability reference, payment reference, the play option a play used, and turn or sequence information.

#### Scenario: Banish causes are distinguishable
- **WHEN** one card is banished in a challenge and another is banished by an ability
- **THEN** their event records identify the different causes

#### Scenario: Simultaneous departures preserve causation
- **WHEN** several cards leave play as part of the same resolution batch
- **THEN** their event records preserve the batch context and sequence needed to evaluate last-known information and causation

#### Scenario: Plays record their play option
- **WHEN** a card is played by a turn action or by a resolving effect
- **THEN** the played-card event records which named play option was used, so trigger filters and conditions can read how the card entered play
