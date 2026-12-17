# Spec Delta

## ADDED Requirements

### Requirement: Damage taken trigger vocabulary
The system SHALL represent damage dealt to a character as a typed trigger predicate over recorded damage events, with an optional source-card filter (the ability's own object only) and an optional victim-owner scope relative to the watching controller, so wordings such as "whenever an opposing character is damaged" are expressible without text parsing.

#### Scenario: Damaging an opposing character creates a trigger opportunity
- **WHEN** a character owned by the watcher's opponent takes damage from a challenge or an effect
- **THEN** a trigger scoped to opposing victims queues one trigger opportunity for the event

#### Scenario: Damaging the watcher's own character does not match an opposing scope
- **WHEN** the damaged character is owned by the watching controller and the trigger scopes to opponents
- **THEN** the trigger does not queue

#### Scenario: A source-scoped damage trigger watches only its own object
- **WHEN** the trigger filters its card to the ability's source
- **THEN** only damage to that object creates a trigger opportunity

#### Scenario: Malformed damage triggers are rejected
- **WHEN** a damage trigger scopes to the iterated player or filters its card by a reference other than the ability's own source card
- **THEN** validation fails with a stable diagnostic instead of configuring a trigger that can never match

### Requirement: Damage removed trigger vocabulary
The system SHALL represent damage removal as a typed trigger predicate over recorded damage-removed events, with an optional source-card filter and an optional remover scope relative to the watching controller, so wordings such as "whenever you remove 1 or more damage from a character" are expressible.

#### Scenario: The remover's removal creates a trigger opportunity
- **WHEN** an effect controlled by the watching controller removes one or more damage from a character
- **THEN** a you-scoped removal trigger queues one trigger opportunity

#### Scenario: Zero-amount removal records nothing
- **WHEN** a removal resolves against a character with no damage
- **THEN** no removal event is recorded and no trigger opportunity occurs

#### Scenario: Malformed removal triggers are rejected
- **WHEN** a removal trigger scopes to the iterated player or filters its card by a non-source reference
- **THEN** validation fails with a stable diagnostic

### Requirement: Proposed-event replacement conditions
The system SHALL evaluate replacement applicability with the facts of the proposed event (event kind, victim objects, amount) in scope, and SHALL expose those facts to card data as a replacement-only predicate over the proposed event and a value reading the proposed amount, so wordings such as "if a character of yours would be dealt damage, remove that much damage from this character instead" are expressible without text parsing.

#### Scenario: The proposed amount is readable in the rewrite
- **WHEN** a replacement whose predicate matches a proposed damage event rewrites it
- **THEN** the rewriting clause can read the proposed damage amount and uses it as its own amount

#### Scenario: A non-matching proposed event leaves the node alone
- **WHEN** a proposed event's kind or victims do not satisfy the replacement's predicate
- **THEN** the proposed node resolves unchanged

#### Scenario: Proposed-event conditions outside replacements are rejected
- **WHEN** a triggered-ability condition, duration condition, or guard uses a proposed-event predicate
- **THEN** validation fails with a stable diagnostic

### Requirement: Challenge participation condition vocabulary
The system SHALL expose challenge participation to conditions as a source-scoped predicate over the in-progress challenge record, so wordings such as "while this character is being challenged" work in static conditions.

#### Scenario: The defender-side condition holds during the challenge
- **WHEN** the scope's source object is the defender of the challenge currently in progress
- **THEN** the defender-side participation condition holds for static-ability evaluation

#### Scenario: The condition fails without an active challenge
- **WHEN** no challenge is in progress or the source is not a participant in the recorded role
- **THEN** the condition does not hold

### Requirement: Any-of static target queries
The system SHALL allow a static ability's target to be an any-of group of queries where the modifier applies when at least one sub-query matches, so a single named ability can cover wordings such as "Prince, Princess, King, or Queen characters" without printing duplicate ability names.

#### Scenario: Each matching classification receives the modifier
- **WHEN** a static ability targets an any-of group of four single-classification queries and characters of each classification are in play
- **THEN** each matching character receives the modifier and non-matching characters do not

#### Scenario: An empty any-of target is rejected
- **WHEN** validation encounters an any-of target with no queries
- **THEN** validation fails because the target could never match

### Requirement: Bound printed-cost play restriction
The system SHALL allow an effect-initiated play to cap a candidate's printed cost at the printed cost of a bound card's definition, alongside the existing fixed printed-cost comparison, so wordings such as "play a character with the same cost or less for free" are expressible.

#### Scenario: A candidate at the bound cost is legal
- **WHEN** the effect plays a character whose printed cost equals the bound card's printed cost
- **THEN** the play passes the restriction check

#### Scenario: A more expensive candidate is refused
- **WHEN** the only candidate's printed cost exceeds the bound card's printed cost
- **THEN** the play fails loudly with a restriction violation and no partial state

#### Scenario: A missing or ambiguous binding fails loudly
- **WHEN** the restriction names a binding that holds no cards or more than one card
- **THEN** the play errors instead of silently widening the bound
