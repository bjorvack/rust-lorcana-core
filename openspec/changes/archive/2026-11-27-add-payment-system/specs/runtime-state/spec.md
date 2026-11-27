# Spec Delta

## Purpose

Extends the runtime state with the resources, operations, and provenance that the payment layer consumes: ink card readiness, ink drop counters, cost exertion transitions, payment modifiers, and payment provenance on events.

## ADDED Requirements

### Requirement: Ink card readiness
The system SHALL store ready and exerted state for card instances in the inkwell, SHALL place inked cards into the inkwell ready, and SHALL provide ready and exert transitions for ink cards.

#### Scenario: Inked card enters ready
- **WHEN** a card is put into the inkwell, whether by the ink turn action or by an effect
- **THEN** the instance is stored facedown and ready

#### Scenario: Exerted ink is unavailable as payment
- **WHEN** a query asks for the available ink of a player
- **THEN** only ready ink cards count, and exerted ink cards remain in the inkwell without counting

### Requirement: Ink drop counters
The system SHALL represent ink drop counters as counters held in the Inkwell that can be removed to pay ink costs, distinct from ink cards and not counted as ink cards.

#### Scenario: Removing counters pays ink
- **WHEN** ink drop counters are removed as part of a payment
- **THEN** the counters leave the inkwell and the removal is recorded as a payment operation

#### Scenario: Counters and ink cards are distinct resources
- **WHEN** a payment plan or query accounts for available payment resources
- **THEN** ready ink cards and ink drop counters are reported and tracked separately

### Requirement: Cost exertion transitions
The system SHALL provide atomic exert and ready transitions for in-play objects and ink cards so payments can reserve and apply exertions without partial state.

#### Scenario: Object is exerted as part of a cost
- **WHEN** a payment plan exerts an in-play object
- **THEN** the exertion is applied through an atomic transition that either fully applies or leaves the object ready

### Requirement: Payment modifiers
The system SHALL store payment modifiers with their source, scope, and duration so a quoted total can be calculated without rewriting a declared cost, and modifiers SHALL stop applying when their duration ends or their source no longer qualifies.

#### Scenario: Modifier does not rewrite declared cost
- **WHEN** a payment modifier reduces the amount paid for a card
- **THEN** the card’s declared cost is unchanged and the modifier is recorded separately with its source

#### Scenario: Modifier with ended duration no longer applies
- **WHEN** a modifier’s duration has ended
- **THEN** quoted costs no longer include its adjustment

### Requirement: Payment provenance
The system SHALL record the payment reference, purpose, and consumed resources on events caused by payments so historical queries can distinguish paying ink from removing resources for another purpose.

#### Scenario: Paid ink is distinguishable from other removal
- **WHEN** ink is exerted to play a card and ink drop counters are removed for another purpose in the same game
- **THEN** their event records and payment history identify the different purposes
