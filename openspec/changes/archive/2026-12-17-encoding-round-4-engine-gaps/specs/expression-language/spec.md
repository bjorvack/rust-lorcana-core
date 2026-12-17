# Spec Delta

## ADDED Requirements

### Requirement: Discard trigger vocabulary
The system SHALL represent a card being discarded from a hand as a typed trigger predicate over recorded discard events, with an optional printed-definition filter and an optional owner scope resolved against the discarded card's owner, so wordings such as "whenever your opponent discards a card" are expressible. One event is recorded per discarded card, so a batch discard is one trigger opportunity per card.

#### Scenario: An opponent's discard fires an opponent-scoped trigger
- **WHEN** an effect discards a card from the opponent's hand while the watcher is in play
- **THEN** a trigger scoped to the opponent queues one trigger opportunity, even though the event's controller is the discarding effect

#### Scenario: The controller's own discard does not match an opponent scope
- **WHEN** the discarding effect discards a card from the watching controller's own hand
- **THEN** an opponent-scoped discard trigger does not queue

#### Scenario: The filter reads the discarded card's printed definition
- **WHEN** the discarded card's definition does not satisfy the filter's kind, classification, or name requirements
- **THEN** the trigger does not queue

#### Scenario: Malformed discard triggers are rejected
- **WHEN** a discard trigger scopes to the iterated player or a binding-derived owner, or its filter uses a reference-derived name
- **THEN** validation fails with a stable diagnostic

### Requirement: Player-lore value
The system SHALL expose a player's current lore total as a value expression with single-player scopes only — the evaluating controller and, inside per-player iteration, the iterated player — so wordings such as "each opponent with more lore than you loses 1 lore" are expressible as a value comparison inside per-player iteration.

#### Scenario: A per-opponent comparison reads both players' lore
- **WHEN** a per-player effect over all opponents compares the iterated player's lore with the controller's lore
- **THEN** the condition resolves both totals and the branch runs only for opponents with more lore than the controller

#### Scenario: Multi-player scopes fail loudly
- **WHEN** a player-lore value is evaluated with a multi-player or binding-derived scope, or for the iterated player outside per-player iteration
- **THEN** evaluation fails loudly instead of returning a guessed total

#### Scenario: Malformed player-lore values are rejected
- **WHEN** a card file uses a player-lore value with a multi-player or binding-derived scope
- **THEN** validation fails with a stable diagnostic

### Requirement: Played-card source relation
The system SHALL let a play-trigger filter require the played card to be, or not be, the trigger's own source object, so wordings such as "whenever you play another item" are expressible. A trigger with no source object can never establish the relation.

#### Scenario: The watcher's own play is excluded
- **WHEN** the item carrying the ability is itself played
- **THEN** an other-than-source play trigger does not queue for that play

#### Scenario: Another card's play fires
- **WHEN** a different card of the filtered kind is played while the watcher is in play
- **THEN** the other-than-source play trigger queues one trigger opportunity

#### Scenario: A source-less floating other-than-source trigger matches nothing
- **WHEN** a floating generated trigger with no source object uses the other-than-source relation
- **THEN** the trigger matches no play event instead of matching every play

#### Scenario: Malformed played-card filters are rejected
- **WHEN** a played-card trigger filter uses a reference-derived name
- **THEN** validation fails with a stable diagnostic

### Requirement: Challenged-this-turn state filter
The system SHALL provide a card-state filter matching in-play characters that were the defender of a challenge declared during the current turn, so wordings such as "banish chosen character who was challenged this turn" are expressible.

#### Scenario: A challenged defender matches
- **WHEN** a character is challenged and the challenge is declared
- **THEN** a selection or query filtering on the challenged-this-turn state offers only that character among the characters in play

#### Scenario: Characters not challenged do not match
- **WHEN** another character in play was not challenged this turn
- **THEN** the filter does not match it

#### Scenario: The record clears at the turn boundary
- **WHEN** the turn advances
- **THEN** no character matches the challenged-this-turn filter until a new challenge is declared in the new turn
