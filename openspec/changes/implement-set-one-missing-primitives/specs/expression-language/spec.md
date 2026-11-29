# Spec Delta

## ADDED Requirements

### Requirement: Set 1 trigger event vocabulary
The system SHALL represent Set 1 trigger events for playing cards of configured kinds, classifications, or names, and for cards being banished in challenges, as typed event predicates rather than text parsing.

#### Scenario: Play-kind trigger matches the played card
- **WHEN** a trigger predicate is configured for playing a character, item, action, or configured subset of those cards
- **THEN** only matching play events create trigger opportunities

#### Scenario: Challenge-banish trigger preserves provenance
- **WHEN** a character is banished in a challenge
- **THEN** a trigger predicate can distinguish that banishment from other banishments and expose the affected card and participants through event provenance

### Requirement: Source-aware static targets
The system SHALL provide a typed way for a static ability to target its own source object without matching same-name copies or parsing the source card's name.

#### Scenario: Two copies remain independent
- **WHEN** two copies of the same static-ability card are in play
- **THEN** each copy's source-aware modifier applies to its own object only and neither copy is modified by the other's source target

### Requirement: Cost-bounded card queries
The system SHALL support card-query constraints comparing configured cost values so effects can select cards with cost at most, at least, equal to, or within configured bounds.

#### Scenario: Cost ceiling filters candidates
- **WHEN** an effect may choose a card with cost two or less
- **THEN** candidates with cost three or more are illegal while every otherwise matching card with cost two or less remains legal

### Requirement: Generated ongoing operation vocabulary
The system SHALL represent payment modifiers, floating triggers, delayed triggers, continuous modifiers, and conditional banishment or replacement effects as typed generated operations with explicit scope, duration, source, and provenance.

#### Scenario: Generated operation retains provenance
- **WHEN** an effect creates an ongoing operation that applies later in the turn or game
- **THEN** the operation carries typed source, controller, creation event, target scope, and duration information sufficient for later evaluation and audit

#### Scenario: Unsupported generated operation fails loudly
- **WHEN** a configured generated operation cannot be represented or evaluated
- **THEN** validation or resolution reports the unsupported primitive rather than silently treating the originating card text as absent

### Requirement: Movement state and reveal vocabulary
The system SHALL allow typed zone-movement effects to specify destination readiness or exertion where the destination supports it and to specify whether moved or selected cards are revealed, independently of destination visibility defaults.

#### Scenario: Exerted inkwell movement is explicit
- **WHEN** card text moves a card into the inkwell facedown and exerted
- **THEN** the effect vocabulary records both the facedown visibility and exerted state rather than relying on a card-specific exception

#### Scenario: Reveal is explicit
- **WHEN** card text reveals a card while moving it or as part of its selection
- **THEN** the typed effect records that reveal so public visibility can be derived without inferring it from the move destination alone
