# runtime-state Specification

## Purpose
Provides the deterministic state substrate for the engine: distinct object lifetimes, ordered players, zones and visibility, stacks, characteristic modifiers, provenance-bearing events, and reproducible execution.

## Requirements

### Requirement: Distinct identity lifetimes
The system SHALL distinguish a card’s configured mechanics, a physical card instance, one lifetime in play, an ability instance, a generated effect instance, and one recorded event, and SHALL reset the in-play object lifetime when a card leaves play.

#### Scenario: Returning card is a new in-play object
- **WHEN** a card leaves play and later enters play again
- **THEN** it keeps its physical card identity but receives a fresh in-play object lifetime, losing damage and gained effects from the previous lifetime

#### Scenario: Generated effect remains independently addressable
- **WHEN** a card creates a floating trigger or modifier and later leaves play
- **THEN** the generated effect retains its own effect identity and lifetime according to its duration

### Requirement: Deterministic headless commands
The system SHALL accept explicit player choices and commands, validate legality, and produce deterministic state transitions without UI, networking, or hidden global randomness.

#### Scenario: Same seed reproduces state
- **WHEN** the same command sequence and seeded random choices are replayed
- **THEN** the final state, event log, and observable outputs are identical

#### Scenario: Illegal command does not commit events
- **WHEN** a player submits a command that is not legal in the current state
- **THEN** the command is rejected without changing game state or emitting committed events

### Requirement: Ordered players
The system SHALL store players as an ordered collection with an active-player cursor and SHALL not assume that there is always exactly one opponent.

#### Scenario: Turn order follows the cursor
- **WHEN** a turn ends
- **THEN** the active-player cursor advances through the ordered player list in turn order

#### Scenario: Player selector is not two-player specific
- **WHEN** a selector refers to controller, active player, opponents, all players, or a chosen player
- **THEN** the selector resolves against the ordered player model rather than a fixed two-player constant

### Requirement: Zones and visibility
The system SHALL model deck, hand, play, inkwell, discard, and bag zones; SHALL separate public and private zones from face-up, face-down, revealed, and privately-known visibility; and SHALL prevent inspection of inkwell card faces.

#### Scenario: Inkwell faces remain hidden
- **WHEN** any player, including the owner, queries cards in the inkwell
- **THEN** the response does not expose the face of an inked card

#### Scenario: Visibility is independent of zone
- **WHEN** a card is face down or revealed in a zone
- **THEN** its visibility state is tracked separately from the zone itself

### Requirement: Authorized private-zone inspection
The system SHALL allow an explicit visibility override for an effect that inspects a private zone, and its event record SHALL identify that the look occurred without exposing inspected card identities in public views.

#### Scenario: Authorized look sees private cards
- **WHEN** an effect authorizes a player to look at cards in a private zone
- **THEN** the look is performed under that override and the card faces are visible only to the authorized viewer

#### Scenario: Public view shows the look without identities
- **WHEN** a look event in a private zone is observed from a public view
- **THEN** it shows that a look occurred without revealing which cards were seen

### Requirement: In-play distinction
The system SHALL distinguish membership in the Play zone from being considered in play, so that facedown cards and cards underneath another card are not treated as in-play objects.

#### Scenario: Facedown card is not in play
- **WHEN** a card occupies the Play zone while facedown
- **THEN** it is not treated as an in-play object for rules that count or target cards in play

#### Scenario: Card underneath a stack is not in play
- **WHEN** a card is underneath another card in a stack
- **THEN** it is not treated as an in-play object even though its zone is Play

### Requirement: Stack state and atomic movement
The system SHALL represent stacks as ordered entries whose top card supplies current characteristics, while preserving stack-wide ready/exerted state, drying state, damage, and modifiers, and SHALL move a stack atomically unless an effect explicitly extracts one card.

#### Scenario: Top card supplies characteristics
- **WHEN** a card is shifted onto another card
- **THEN** current rules text, statistics, and type come from the top card, while cards underneath retain identity without contributing rules text

#### Scenario: Stack state is shared
- **WHEN** a shifted card is played onto an exerted or drying card
- **THEN** the resulting top card is exerted or drying as required by the stack state

#### Scenario: Default stack move is atomic
- **WHEN** the top card leaves play through a normal move
- **THEN** the whole stack moves together in one zone-transition batch rather than leaving cards behind

### Requirement: Modifiers preserve printed characteristics
The system SHALL calculate current characteristics from printed values plus active modifiers, SHALL not overwrite printed values, and SHALL preserve raw signed values while clamping only effective gameplay values.

#### Scenario: Printed value is not mutated
- **WHEN** a modifier changes a characteristic
- **THEN** the card’s printed value remains available and unchanged

#### Scenario: Modifier amount uses its intended timing
- **WHEN** a modifier is resolved once versus continuously recalculated
- **THEN** its amount is evaluated according to that declared timing rather than always rereading current state

### Requirement: Event provenance
The system SHALL record game occurrences with event identity, kind, source, cause, controller, affected cards and players, origin and destination, action or ability reference, payment reference, and turn or sequence information.

#### Scenario: Banish causes are distinguishable
- **WHEN** one card is banished in a challenge and another is banished by an ability
- **THEN** their event records identify the different causes

#### Scenario: Simultaneous departures preserve causation
- **WHEN** several cards leave play as part of the same resolution batch
- **THEN** their event records preserve the batch context and sequence needed to evaluate last-known information and causation

### Requirement: Deterministic replay and views
The system SHALL support a seeded random source, complete event log, replayable choices, deterministic snapshots, and public/private views that do not leak hidden information.

#### Scenario: Replay reconstructs state
- **WHEN** a game is replayed from its seed, command choices, and event log
- **THEN** the resulting state matches the recorded deterministic snapshot

#### Scenario: Private view does not leak
- **WHEN** a view is produced for a player
- **THEN** it exposes only information that player is allowed to know, including for private zones and hidden card faces

### Requirement: State invariants
The system SHALL maintain invariants that a card instance exists in only one zone, object instances are not duplicated, modifiers do not outlive their durations, and stack cards underneath the top card are not counted as in play.

#### Scenario: Card cannot occupy two zones
- **WHEN** a transition is applied that would place one physical card in two zones
- **THEN** the transition fails or is represented as one atomic move, and the invariant remains true

#### Scenario: Expired modifier is removed
- **WHEN** a modifier’s duration expires
- **THEN** it no longer contributes to characteristic calculations even if its source object remains addressable

### Requirement: Ink card readiness
The system SHALL store ready and exerted state for card instances in the inkwell, SHALL place inked cards into the inkwell ready, and SHALL provide ready and exert transitions for ink cards.

#### Scenario: Inked card enters ready
- **WHEN** a card is put into the inkwell, whether by the ink turn action or by an effect
- **THEN** the instance is stored facedown and ready

#### Scenario: Exerted ink is unavailable as payment
- **WHEN** a query asks for the available ink of a player
- **THEN** only ready ink cards count, and exerted ink cards remain in the inkwell without counting

### Requirement: Ink drop counters
The system SHALL represent ink drop counters as counters held in the Inkwell that can be removed to pay ink costs, distinct from ink cards and not counted as ink cards.

#### Scenario: Removing counters pays ink
- **WHEN** ink drop counters are removed as part of a payment
- **THEN** the counters leave the inkwell and the removal is recorded as a payment operation

#### Scenario: Counters and ink cards are distinct resources
- **WHEN** a payment plan or query accounts for available payment resources
- **THEN** ready ink cards and ink drop counters are reported and tracked separately

### Requirement: Cost exertion transitions
The system SHALL provide atomic exert and ready transitions for in-play objects and ink cards so payments can reserve and apply exertions without partial state.

#### Scenario: Object is exerted as part of a cost
- **WHEN** a payment plan exerts an in-play object
- **THEN** the exertion is applied through an atomic transition that either fully applies or leaves the object ready

### Requirement: Payment modifiers
The system SHALL store payment modifiers with their source, scope, and duration so a quoted total can be calculated without rewriting a declared cost, and modifiers SHALL stop applying when their duration ends or their source no longer qualifies.

#### Scenario: Modifier does not rewrite declared cost
- **WHEN** a payment modifier reduces the amount paid for a card
- **THEN** the card’s declared cost is unchanged and the modifier is recorded separately with its source

#### Scenario: Modifier with ended duration no longer applies
- **WHEN** a modifier’s duration has ended
- **THEN** quoted costs no longer include its adjustment

### Requirement: Payment provenance
The system SHALL record the payment reference, purpose, and consumed resources on events caused by payments so historical queries can distinguish paying ink from removing resources for another purpose.

#### Scenario: Paid ink is distinguishable from other removal
- **WHEN** ink is exerted to play a card and ink drop counters are removed for another purpose in the same game
- **THEN** their event records and payment history identify the different purposes
