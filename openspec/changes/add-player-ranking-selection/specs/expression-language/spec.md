# Spec Delta

## ADDED Requirements

### Requirement: Player-ranking selection

The system SHALL rank players by the count of cards matching a counted
query, offer the players tied for the maximum as the selection's
candidates, and emit the winner set in turn order so tied rankings are
deterministic.

#### Scenario: The larger hand ranks alone
- **WHEN** one player's hand holds more matching cards than every other player's
- **THEN** only that player is offered as a candidate

#### Scenario: Tied hands both rank
- **WHEN** two or more players tie for the maximum count
- **THEN** all tied players are offered as candidates, in turn order

#### Scenario: No matching cards ranks everyone
- **WHEN** no player's hand holds a matching card
- **THEN** every player is offered, the empty maximum counting all at zero

### Requirement: Winner set as an iteration scope

The system SHALL bind the selected winner set as a players binding and
let a per-player effect iterate it, so the ranked winners act through the
pending-choice flow.

#### Scenario: Each winner discards
- **WHEN** a player-ranking selection binds its winner set and a
  per-player discard iterates the bound players
- **THEN** each winner chooses and discards from their own hand, and
  players outside the winner set do not act

### Requirement: Ranking scope validation

The system SHALL reject, at card-validation time, a ranking criterion
whose counted query scopes its owner to a single player, and a player
selection that carries no ranking criterion.

#### Scenario: A single-player ranking is rejected
- **WHEN** a ranking criterion's query scopes its owner to `You` or a
  bound player instead of `Any`
- **THEN** card validation reports `invalid-player-selection`

#### Scenario: A criterion-less player selection is rejected
- **WHEN** a player selection effect carries no ranking criterion
- **THEN** card validation reports `invalid-player-selection`, because a
  plain player selection has no candidate set to offer
