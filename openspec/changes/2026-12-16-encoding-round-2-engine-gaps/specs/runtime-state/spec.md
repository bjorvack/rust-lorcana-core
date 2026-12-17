# Spec Delta

## ADDED Requirements

### Requirement: Effect-controller duration anchoring
The system SHALL anchor player-relative modifier and rule-modifier durations (`UntilStartOfNextTurn`, `DuringNextTurn`) to the controller of the effect that created them, captured at creation, so an effect resolving during any player's turn resolves "your next turn" against its own controller (CR 3.2.1.3, CR 6.1.13).

#### Scenario: A boost granted during the opponent's turn expires at the controller's next turn
- **WHEN** an effect controlled by player A grants "+1 {S} until the start of your next turn" while player B's turn is active
- **THEN** the boost ends at the start of player A's next turn and does not persist through it

#### Scenario: The same grant made during the controller's turn is unchanged
- **WHEN** the same effect resolves during its controller's turn
- **THEN** the boost ends at the start of the controller's next turn exactly as before

### Requirement: In-progress challenge state
The system SHALL record the challenger and defender of the challenge currently in progress, from its declaration to its end step, as game state visible to state-driven evaluation.

#### Scenario: The window spans declaration through the end step
- **WHEN** a challenge declaration commits and until its end step completes
- **THEN** the recorded challenge names both participants

#### Scenario: The record is cleared after the challenge
- **WHEN** the challenge's end step completes
- **THEN** no challenge is recorded

## ADDED Requirements

### Requirement: Granted complete abilities carry their payload and trigger
The system SHALL resolve a granted complete ability's definition from the granting card at grant time, store it on the granted ability instance, and scan granted triggered abilities for triggering events like printed ones, with the bearer character as the trigger's source and the grant's lifetime bounded by its duration anchor.

#### Scenario: A granted banish trigger fires for the bearer
- **WHEN** a character carries a granted "when this character is banished in a challenge, return this card to your hand" ability and is banished in a challenge
- **THEN** the granted trigger queues from the banishment event and its effect returns the granted card to its owner's hand

#### Scenario: The grant dies with its duration
- **WHEN** the grant's duration ends
- **THEN** the granted ability no longer triggers

#### Scenario: Granting an undefined ability fails loudly
- **WHEN** a grant names an ability the granting card does not define
- **THEN** resolution errors instead of creating a dead instance
