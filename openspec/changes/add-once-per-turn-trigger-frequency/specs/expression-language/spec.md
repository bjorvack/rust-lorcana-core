# Spec Delta

## ADDED Requirements

### Requirement: Once-per-turn trigger frequency

The system SHALL limit a triggered ability marked once-per-turn to one
successful resolution per turn, per the trigger's controller, resetting
at the turn boundary.

#### Scenario: The trigger fires once
- **WHEN** the trigger's event occurs twice in one turn and the ability
  resolved the first time
- **THEN** the second occurrence does not queue the ability

#### Scenario: The limit resets
- **WHEN** the next turn begins
- **THEN** the trigger can fire again

#### Scenario: A consumed event is not re-counted
- **WHEN** the event occurs a second time after the ability failed to
  resolve (its condition failed or its targets were gone)
- **THEN** the once-per-turn limit is not consumed by the failed
  occurrence
