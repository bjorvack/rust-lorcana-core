# Spec Delta

## ADDED Requirements

### Requirement: Derived grant-payload status
The system SHALL treat an empty-named activated ability as a grant payload only when a static `GrantAbility` on the same definition references its ability id; an empty-named activated ability no grant on its definition references SHALL be directly activatable as the card's own printed ability.

#### Scenario: An unnamed printed ability activates directly
- **WHEN** an object's definition carries an empty-named activated ability that no static grant on the definition references, and the ability's cost is payable
- **THEN** the player activates it directly and the cost is paid in full

#### Scenario: A referenced empty-named ability stays payload-only
- **WHEN** an object's definition carries an empty-named activated ability that a static grant on the same definition references, and no active grant covers the object
- **THEN** direct activation is rejected as an unknown ability

#### Scenario: A payload elsewhere does not change a neighboring card
- **WHEN** another card's grant payload is in play and a different card carries an unreferenced empty-named ability
- **THEN** the unreferenced ability activates directly

### Requirement: Prevent-play static modifier
The system SHALL provide a continuous static modifier that prevents the scoped players from playing cards of a denied kind while the static's source is in play and its condition holds. Validation SHALL reject player scopes that can never resolve on a static.

#### Scenario: The denied kind cannot be played
- **WHEN** a prevented player declares playing a card of the denied kind while the source is in play and the condition holds
- **THEN** the play is rejected before anything is planned or paid, and the card stays where it was

#### Scenario: Other kinds and unscoped players still play
- **WHEN** a card of another kind is played, or a player outside the static's player scope plays the denied kind
- **THEN** the play proceeds normally

#### Scenario: Effect-initiated plays honor the prevention
- **WHEN** an effect plays a card of the denied kind for a prevented player
- **THEN** the candidate is refused as a play-restriction violation without a partial play

#### Scenario: The prevention ends with its source
- **WHEN** the static's source leaves play
- **THEN** the denied kind becomes playable again

#### Scenario: Unresolvable player scopes are rejected
- **WHEN** the modifier scopes the iterated player or a binding's owner
- **THEN** validation fails with the invalid-trigger-scope diagnostic

### Requirement: Payment-bound cost leaves
The system SHALL provide a discard cost leaf that records the cards it paid under a declared binding name, so the paying ability's effect can read "the paid card" through a payment reference.

#### Scenario: The payment binding reaches the effect
- **WHEN** an activated ability's cost discards cards through the payment-bound leaf and its effect reads the payment reference
- **THEN** the reference resolves to exactly the cards that payment discarded

#### Scenario: An undeclared payment name fails validation
- **WHEN** an effect reads a payment reference the ability's cost never declared
- **THEN** validation fails with the unresolved-binding diagnostic

### Requirement: Payment references read printed definitions
The system SHALL resolve a characteristic read on a payment reference from the paid card's printed definition, because the paid card has left play. The read SHALL require the payment binding to hold exactly one card and SHALL fail loudly when the definition has no such printed characteristic.

#### Scenario: The discarded character's lore is the amount
- **WHEN** the effect gains lore equal to the paid character's printed lore value
- **THEN** the gained amount equals that printed value, including zero

#### Scenario: A paid card without the characteristic fails loudly
- **WHEN** the payment bound a card whose definition has no printed value for the read characteristic
- **THEN** the resolution fails with an unsupported-value error instead of reading zero

### Requirement: Played-card characteristic filters
The system SHALL let a play trigger's filter compare a characteristic of the played card's printed definition against a value expression, mirroring the query stat-filter shape. The comparison SHALL read printed data (instances keep their definition after leaving play) and the threshold SHALL evaluate at trigger time without effect bindings.

#### Scenario: The strength floor gates the trigger
- **WHEN** a played character's printed strength satisfies the comparison
- **THEN** the trigger queues; a played character below the threshold does not queue

#### Scenario: The filter composes with the other provenance filters
- **WHEN** a trigger requires a kind (at the trigger), a classification, and a characteristic comparison
- **THEN** the trigger queues only when every filter holds at once

#### Scenario: The threshold reads no effect bindings
- **WHEN** the threshold value expression references a binding
- **THEN** validation fails with the unresolved-binding diagnostic
