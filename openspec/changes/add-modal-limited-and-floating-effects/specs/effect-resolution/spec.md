# Spec Delta

## ADDED Requirements

### Requirement: Add modal limited and floating effects
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Once per turn
- **WHEN** an ability limited to once per turn that resolved this turn and it is activated again
- **THEN** it is rejected

#### Scenario: Modal choice
- **WHEN** a "choose one" action with two legal modes and the player chooses the second
- **THEN** only the second mode's effects resolve
