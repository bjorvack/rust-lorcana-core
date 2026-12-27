# Spec Delta

## ADDED Requirements

### Requirement: Location scenario operations

The system SHALL provide declarative scenario operations for locations (placement, movement to a location, at-location and location-lore assertions) with the same closed-format and fail-loud rules as the rest of the vocabulary.

#### Scenario: Characters move in scenarios
- **WHEN** an Act moves a labelled character to a labelled location
- **THEN** the move resolves through the engine and arrival triggers fire before expectations run

#### Scenario: Location assertions observe membership
- **WHEN** an expectation asserts a card is at a location
- **THEN** the runner checks effective location membership

#### Scenario: Unknown operations still refuse
- **WHEN** a scenario uses an operation the runner lacks
- **THEN** the run fails naming the operation
