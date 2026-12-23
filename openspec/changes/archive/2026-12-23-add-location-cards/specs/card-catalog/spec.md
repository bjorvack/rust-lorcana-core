# Spec Delta

## ADDED Requirements

### Requirement: Add location cards
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Moving a character
- **WHEN** a character and a location with move cost 2 are in play and the active player pays 2 ink and moves the character to that location
- **THEN** the character is at that location, a subsequent move to the same location does nothing and costs nothing, and another legal move to a different location is allowed if the player pays its move cost (CR 4.7.1–4.7.3)

#### Scenario: Location banish
- **WHEN** a location with 3 willpower and a character at it takes 3 damage
- **THEN** the location is banished and the character remains in play but is no longer at a location (CR 1.8.1.4, CR 5.6.6)
