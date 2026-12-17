# Spec Delta

## ADDED Requirements

### Requirement: Per-player optional effects ask the iterated player
The system SHALL offer an optional clause inside per-player iteration to the player currently being iterated, so wordings such as "each player may draw a card" give every player their own decision.

#### Scenario: Each player decides independently
- **WHEN** an optional iterated draw resolves inside per-player iteration over two players
- **THEN** each player is asked in turn order, and a decline by one player does not decide the other

#### Scenario: The iterating controller no longer decides for others
- **WHEN** the first player declines
- **THEN** the second player still receives their own choice

## MODIFIED Requirements

### Requirement: Effect-initiated card plays
The system SHALL resolve effects that allow or instruct a player to play a card through the normal nested-action and payment machinery, with explicit permissions, costs, timing, and rollback behavior, validating each candidate against the play's declared source zone rather than assuming the hand and failing loudly when a candidate is not in the declared zone of the playing player.

#### Scenario: Effect play uses ordinary legality
- **WHEN** an effect permits a player to play a matching card
- **THEN** only cards satisfying the effect's restrictions and normal play requirements are legal, and the play resolves through the shared payment and stack timing path

#### Scenario: Unplayed effect play does not mutate state
- **WHEN** an optional effect-initiated play is declined or no legal card exists
- **THEN** no payment, zone transition, trigger, or partial effect occurs for that unmade play

#### Scenario: A play from the deck is accepted
- **WHEN** an effect-initiated play declares the deck as its source zone and the candidate is the playing player's deck card
- **THEN** the play proceeds through the shared payment algebra
