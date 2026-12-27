# Spec Delta

## ADDED Requirements

### Requirement: Location condition primitives

The system SHALL express at-a-location, has-character-here, challenging-a-location, and quested-while-here as state filters and trigger filters that compose with existing condition machinery.

#### Scenario: While-here static tracks movement
- **WHEN** a character moves to or away from the source location
- **THEN** the static's condition re-evaluates without a manual refresh

#### Scenario: Quest-while-here trigger fires
- **WHEN** a character quests while at the source location
- **THEN** the trigger queues once per qualifying quest

#### Scenario: Non-location source fails
- **WHEN** a location-scoped filter is authored on a non-location object
- **THEN** semantic validation rejects the definition
