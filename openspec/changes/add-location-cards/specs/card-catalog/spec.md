# Spec Delta

## ADDED Requirements

### Requirement: Add location cards
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Moving a character
- **WHEN** a ready character and a location with move cost 2 and the player pays 2 ink and moves the character
- **THEN** the character is at that location and cannot be moved to another this turn unless allowed

#### Scenario: Location banish
- **WHEN** a location with 3 willpower and it takes 3 damage
- **THEN** it is banished and characters there are no longer located
