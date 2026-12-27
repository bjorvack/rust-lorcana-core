# Spec Delta

## ADDED Requirements

### Requirement: Per-definition copy limits

The system SHALL let a definition declare a copy limit for deck construction that overrides the default 4-copy limit, and deck legality SHALL enforce the declared limit.

#### Scenario: Declared limit is honored
- **WHEN** a deck contains 5+ copies of a definition declaring up to 99
- **THEN** the deck is legal up to the declared limit

#### Scenario: Default is unchanged
- **WHEN** a definition declares no limit
- **THEN** the 4-copy rule applies
