# Spec Delta

## ADDED Requirements

### Requirement: Leaves-play trigger vocabulary
The system SHALL represent a card leaving play as a typed trigger predicate over recorded departure events, with an optional source-card filter (the ability's own object only) and an optional owner scope relative to the watching controller, so wordings such as "when he leaves play" are expressible.

#### Scenario: A source-scoped trigger fires when its own card leaves play
- **WHEN** the card carrying the ability moves from play to another zone
- **THEN** a leaves-play trigger scoped to the source queues one trigger opportunity, including when the departure is the card's own banishment or return-to-hand

#### Scenario: Another card's departure does not match a source scope
- **WHEN** a different object leaves play while the watcher remains in play
- **THEN** the source-scoped leaves-play trigger does not queue

#### Scenario: Malformed leaves-play triggers are rejected
- **WHEN** a leaves-play trigger filters its card by a reference other than the ability's own source card, or scopes to the iterated player or a card-owner reference
- **THEN** validation fails with a stable diagnostic

### Requirement: Card-moved trigger vocabulary
The system SHALL represent a card moving between zones as a typed trigger predicate over zone-change events, scoped by origin zone, destination zone, the moved card's owner, its kind, and its relation to the trigger's source, so wordings such as "whenever one of your other characters is returned to your hand from play" are expressible.

#### Scenario: A play-to-hand return of another character fires
- **WHEN** a character other than the watcher is moved from play to its owner's hand
- **THEN** a trigger scoped `from: Play, to: Hand, other-than-source, owner: you, kind: Character` queues one trigger opportunity

#### Scenario: The watcher's own return does not match an other-than-source scope
- **WHEN** the card carrying the ability itself is returned to hand
- **THEN** the trigger does not queue

#### Scenario: Moves outside the scoped zones do not match
- **WHEN** a card moves between zones that do not satisfy the origin and destination scopes
- **THEN** the trigger does not queue

#### Scenario: Malformed card-moved triggers are rejected
- **WHEN** a card-moved trigger scopes to the iterated player
- **THEN** validation fails with a stable diagnostic

### Requirement: Damage-count value
The system SHALL expose the current damage on referenced in-play objects as a value expression usable in effect amounts and static amounts, resolving references by source identity or card binding, so wordings such as "draw cards equal to the damage on chosen character" and "+1 {L} for each 1 damage on him" are expressible.

#### Scenario: The value reads current damage
- **WHEN** the referenced character carries damage counters
- **THEN** the value equals the total damage on the referenced objects at evaluation time

#### Scenario: A reference off play fails loudly
- **WHEN** a referenced card is not in play
- **THEN** evaluation returns an unsupported-value error instead of a silent zero

### Requirement: Multi-keyword static grants
The system SHALL grant several keywords from one named static ability, so wordings such as "gains Resist +1 and Ward" are expressible without splitting one printed ability into several same-named abilities.

#### Scenario: One static grants two keywords
- **WHEN** a static ability granting Resist +1 and Ward applies to a character
- **THEN** the character's effective keyword set contains both granted keywords while the static's condition holds

#### Scenario: An empty keyword list is rejected
- **WHEN** a multi-keyword grant lists no keywords
- **THEN** validation fails with a stable diagnostic

### Requirement: Per-kind play counting
The system SHALL count the controller's plays of a filtered card kind within the current turn as an event-query value, so wordings such as "whenever you play a second action in a turn" gate triggers by kind, not by any play.

#### Scenario: The count reaches two on the second matching play
- **WHEN** the controller's second action play this turn commits
- **THEN** a trigger conditioned on the count being at least two queues at that play

#### Scenario: Non-matching plays do not advance the count
- **WHEN** the controller's plays include characters and items
- **THEN** only plays matching the queried kind advance the count

### Requirement: Owner-of-binding player reference
The system SHALL provide a player reference that resolves the owner of a single card held by a named binding, for single-player operations in effects, so wordings such as "its player draws a card" are expressible.

#### Scenario: The owner of a bound card draws
- **WHEN** an effect binds one card and a draw references its owner
- **THEN** the draw resolves to the binding's card owner, whoever controls the resolving effect

#### Scenario: Ambiguous bindings fail loudly
- **WHEN** the referenced binding holds no card or more than one card
- **THEN** resolution fails with a loud error instead of guessing a player

#### Scenario: Trigger scopes reject the reference
- **WHEN** a trigger player scope names an owner-of-binding reference
- **THEN** validation fails with a stable diagnostic

### Requirement: Permission-grant effects
The system SHALL permit a normally-illegal action through a typed permission grant with a duration, distinct from prevention, so wordings such as "may challenge ready characters this turn" are expressible.

#### Scenario: The bearer may challenge a ready character
- **WHEN** a character carries an active challenge-ready-characters grant and challenges a ready opposing character
- **THEN** the challenge declaration is accepted despite the exerted-defender requirement

#### Scenario: The grant expires with its duration
- **WHEN** the grant's duration has ended
- **THEN** the exerted-defender requirement applies again

### Requirement: Continuous static ability grants
The system SHALL grant a complete activated ability through a static ability while its condition and target hold, resolved from the granting card's definition at query time, so wordings such as "your characters with Reckless gain '{E} — Gain 1 lore'" are expressible.

#### Scenario: A matching bearer activates the granted ability
- **WHEN** a character matching the static's target carries the granted activated ability's identifier and a player activates it
- **THEN** the activation pays the granted cost and resolves the granted effect

#### Scenario: The grant tracks the board
- **WHEN** the granting static's condition stops holding, or the granter leaves play
- **THEN** the granted ability can no longer be activated on the former bearer

#### Scenario: Grant payloads are not directly activatable
- **WHEN** an activated ability marked as a grant payload (empty printed name) is activated on a card that is not covered by an active grant of it
- **THEN** the activation is rejected as an unknown ability

### Requirement: Carried trigger bindings
The system SHALL let a created trigger snapshot named bindings at creation and resolve its effect against that snapshot, so delayed wordings such as "at the end of the turn, banish them" act on the cards bound earlier in the turn.

#### Scenario: The delayed trigger acts on the snapshot
- **WHEN** an effect binds characters, creates an end-of-turn trigger carrying that binding, and the end-of-turn phase begins
- **THEN** the trigger's effect resolves against the snapshotted cards

#### Scenario: Unestablished carried bindings are rejected
- **WHEN** a created trigger names a binding no earlier clause established
- **THEN** validation fails with a stable diagnostic

### Requirement: Deck-zone effect plays
The system SHALL initiate plays from a declared source zone with an enter-play-exerted flag, so wordings such as "play the revealed top card of your deck for free and exerted" are expressible.

#### Scenario: A deck-top character enters play exerted
- **WHEN** an effect plays a character bound from the deck with enter-exerted
- **THEN** the character enters play exerted, records a free-play event, and dries like a turn-action play

#### Scenario: A deck-top song resolves as nested work
- **WHEN** an effect plays a song from the deck for free
- **THEN** the song's effect resolves as nested action work and the song moves to its owner's discard afterwards

### Requirement: Damage-removed triggers carry a card query
The system SHALL type the damage-removed trigger's card filter as a full card query evaluated against the healed in-play card (its owner resolving the query's player scope), and validation SHALL require the query to target the play zone; the character-damaged trigger keeps the source-only filter discipline.

#### Scenario: Removing damage from one of your characters queues the trigger
- **WHEN** damage is removed from a card matching the query ("one of your characters", play zone) by the trigger's scoped player
- **THEN** the trigger queues

#### Scenario: Removing damage from a non-matching card does not queue
- **WHEN** damage is removed from an opposing character while the query scopes to the watcher's own characters
- **THEN** no trigger opportunity is recorded

#### Scenario: A non-play-zone damage-removed query is rejected
- **WHEN** a card encodes a damage-removed trigger whose query targets another zone
- **THEN** validation fails with `InvalidTriggerScope`
