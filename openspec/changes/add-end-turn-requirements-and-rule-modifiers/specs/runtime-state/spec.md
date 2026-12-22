# Spec Delta

## ADDED Requirements

### Requirement: Add end turn requirements and rule modifiers
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Forced quest
- **WHEN** a character with a quest requirement and no legal quest and the turn ends
- **THEN** the requirement is skipped and no error is raised

#### Scenario: Raised threshold
- **WHEN** an in-play modifier requiring 25 lore from opponents and an opponent reaches 20 lore
- **THEN** the game continues
