# Spec Delta

## ADDED Requirements

### Requirement: Per-turn challenged-defender record
The system SHALL record the defender of each declared challenge in a per-turn set on game state, cleared when the turn advances, observable by the challenged-this-turn state filter.

#### Scenario: A challenge declaration records the defender
- **WHEN** the turn machine commits a challenge declaration
- **THEN** the challenged character's object is in the per-turn defender set

#### Scenario: The turn advance clears the set
- **WHEN** the active player and turn counter advance
- **THEN** the defender set is empty before the new turn's actions
