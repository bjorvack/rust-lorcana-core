# Spec Delta

## ADDED Requirements

### Requirement: Play-option play conditions
The system SHALL record on each played-card event which play option the play used (normal, Shift, Sing, or free) and SHALL expose that provenance to card data as a played-card trigger filter and as a source-scoped condition predicate, so card behavior can distinguish a Shift entry from a base play and from a sung play without card-specific logic.

#### Scenario: Shift-filtered play trigger matches only a Shift entry
- **WHEN** an ability triggers whenever its controller plays a character and requires the play to have used Shift
- **THEN** a Shift play of a matching character creates a trigger opportunity while a base play of the same character does not

#### Scenario: Self-play condition distinguishes the Shift entry
- **WHEN** a played trigger on the character itself carries a condition that the source was played via Shift
- **THEN** the condition holds when the character entered play by Shift and fails when it entered play by its normal play option

#### Scenario: Sung plays match the Sing filter and not the Shift filter
- **WHEN** a song is played by singing and a played-card trigger filter names Shift
- **THEN** the filter does not match, while a filter naming Sing matches the same play

#### Scenario: An unnamed alternate cost matches no named option
- **WHEN** an effect plays a card paying a configured alternate cost that is not one of the card's named play options
- **THEN** the play records no named option and no named-option filter matches it

### Requirement: Ready trigger vocabulary
The system SHALL represent a readying of an in-play object as a typed trigger predicate over the recorded readied events, with an optional source-card filter (the ability's own object only) and an optional player scope relative to the watching controller, so wordings such as "whenever you ready this character" are expressible without text parsing.

#### Scenario: Readying the source creates a trigger opportunity
- **WHEN** the source object is readied during the controller's Ready step or by a resolving effect
- **THEN** a ready trigger scoped to the source and to the readying player creates a trigger opportunity, which resolves at the next bag drain

#### Scenario: Another player's readying does not match a you-scoped trigger
- **WHEN** an effect controlled by the opponent readies the source object and the trigger scope is the watching controller
- **THEN** the trigger does not queue

#### Scenario: Readying an already-ready object records no readying
- **WHEN** a Ready effect resolves on an object that is already ready
- **THEN** no readied event is recorded and no ready trigger occurs, matching the Ready step's read-only-what-is-exerted behavior (CR 3.2.1.1)

#### Scenario: Malformed ready triggers are rejected
- **WHEN** a ready trigger scopes to the iterated player or filters its card by a reference other than the ability's own source card
- **THEN** validation fails with a stable diagnostic instead of configuring a trigger that can never match
