# Spec Delta

## ADDED Requirements

### Requirement: Player-scoped turn-boundary triggers

The system SHALL support turn-start and turn-end triggers scoped to a
player relative to the trigger's controller — your turn, each opponent's
turn, or any turn — through the documented `ControllerIsActive`
composition on the boundary trigger's queue condition rather than a scope
field on the trigger.

#### Scenario: Scoping composition
- **WHEN** a turn-boundary trigger's queue condition is
  `ControllerIsActive`, its negation, or absent
- **THEN** the trigger is scoped to the controller's turn, to each
  opponent's turn, or to any turn, respectively

#### Scenario: Your end step triggers
- **WHEN** the source's controller's end-of-turn phase begins
- **THEN** a trigger scoped to your turn queues

#### Scenario: Each opponent's end step triggers
- **WHEN** an opponent's end-of-turn phase begins
- **THEN** a trigger scoped to each opponent's turn queues once per
  opponent turn

#### Scenario: Other players' turns do not trigger a your-turn trigger
- **WHEN** an opponent's end-of-turn phase begins
- **THEN** a trigger scoped to your turn does not queue

### Requirement: Turn-boundary trigger conditions

The system SHALL compose turn-boundary triggers with conditions
evaluated when the trigger queues, including per-turn event counts and
negated counts read from the event log.

#### Scenario: Condition holds
- **WHEN** the boundary arrives and the condition (an exerted state, a
  board threshold, a per-turn count) holds
- **THEN** the ability queues

#### Scenario: Condition fails
- **WHEN** the boundary arrives and the condition does not hold
- **THEN** the ability does not queue
