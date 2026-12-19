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

The system SHALL model the six zones and separate public and private zones
from face-up, face-down, revealed, and privately-known visibility. Inkwell
card identities SHALL follow the knowledge tiers (CR 4.2.1.1 / 4.2.3.2 /
7.5.6), inkwell card exertion SHALL be exposed as public status (CR 7.5.4),
deck faces SHALL be redacted in every view unless a look effect grants the
knowledge (CR 7.2.2), and free inspection of inkwell faces SHALL stay
prevented (CR 7.5.4).

#### Scenario: Inkwell faces remain hidden

- **WHEN any player, including the owner, queries cards in the inkwell
- **THEN** the response exposes nothing beyond the knowledge tiers report —
  tiered identities and exertion — and no query path performs a free look

#### Scenario: Hand-inked cards are public knowledge

- **WHEN the active player inks a card from their hand via the turn action
- **THEN** every viewer's view identifies that inkwell card

#### Scenario: Effect-inked from hand is owner-only knowledge

- **WHEN an effect puts a card from the owner's hand into their inkwell
  without revealing it
- **THEN** the owner's view identifies the card and every other viewer's view
  leaves it anonymous

#### Scenario: Effect-inked from elsewhere stays unknown

- **WHEN an effect puts a card from another zone into an inkwell and no
  viewer saw it in the source zone
- **THEN** every view, including the owner's, leaves the card anonymous

#### Scenario: Inkwell exertion is public status

- **WHEN the active player pays three ink for a card
- **THEN** each payer's inkwell card view reports exerted, identically for
  every viewer

#### Scenario: Deck faces never leak to their owner

- **WHEN a view is produced for the deck's owner
- **THEN** deck card views carry no definition unless a look effect granted
  that player knowledge of them

#### Scenario: A deck-top look grants knowledge for its window

- **WHEN an effect lets a player look at the top cards of their deck
- **THEN** those cards are identified in that player's view while the
  knowledge is granted and redacted again afterwards

#### Scenario: Visibility is independent of zone

- **WHEN a card is face down or revealed in a zone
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
The system SHALL record game occurrences with event identity, kind, source, cause, controller, affected cards and players, origin and destination, action or ability reference, payment reference, the play option a play used, and turn or sequence information.

#### Scenario: Banish causes are distinguishable
- **WHEN** one card is banished in a challenge and another is banished by an ability
- **THEN** their event records identify the different causes

#### Scenario: Simultaneous departures preserve causation
- **WHEN** several cards leave play as part of the same resolution batch
- **THEN** their event records preserve the batch context and sequence needed to evaluate last-known information and causation

#### Scenario: Plays record their play option
- **WHEN** a card is played by a turn action or by a resolving effect
- **THEN** the played-card event records which named play option was used, so trigger filters and conditions can read how the card entered play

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

### Requirement: Generated operation instances
The system SHALL store generated payment modifiers, continuous modifiers, applied modifiers, rule modifiers, floating triggers, and delayed triggers as typed instances with lifetime identity separate from card and object instances.

#### Scenario: Generated operation survives source lifetime
- **WHEN** a generated operation has a duration independent of its source object and that object leaves play
- **THEN** the operation instance remains evaluable until its own expiry rather than being removed with the source object lifetime

#### Scenario: Generated operation provenance is stable
- **WHEN** a generated operation applies, expires, is consumed, or creates a later trigger instance
- **THEN** events and snapshots can identify its generating effect, source card or object provenance, controller, target scope, and duration without relying on card names or object reuse

### Requirement: Continuous modifier evaluation
The system SHALL continuously evaluate static-ability conditions and dynamic values from current state while their source and target scopes remain applicable.

#### Scenario: Conditional strength recalculates
- **WHEN** a static modifier's amount depends on how many matching cards a player controls and that count changes
- **THEN** affected effective characteristics change immediately without waiting for a new event or manually refreshed modifier

#### Scenario: Continuous target scope includes later entrants
- **WHEN** a continuous static ability generated by a card in play or a continuous game-rule effect applies to a target scope and a matching object enters play
- **THEN** the entering object is evaluated against that scope as it enters play

### Requirement: Applied modifier target capture
The system SHALL capture the affected object set for applied modifiers when the generating effect resolves and SHALL not extend that set to objects entering play later.

#### Scenario: Applied target set remains fixed
- **WHEN** an applied modifier affects matching objects present at resolution and a matching object enters play afterward
- **THEN** only the originally captured objects remain affected for the modifier's duration

### Requirement: Rule modifier evaluation state
The system SHALL retain active rule modifiers as typed state or derivable continuous state sufficient to evaluate quest, challenge, readying, and related permissions at each rules-defined legality seam.

#### Scenario: Prevention overrides permission
- **WHEN** one active effect permits an action and another active effect prevents that same action
- **THEN** evaluation reports the action as illegal because prevention supersedes permission

#### Scenario: Source removal ends source-dependent rule modifier
- **WHEN** a continuous source-dependent rule modifier's source leaves play
- **THEN** the restriction stops applying immediately while independent generated restrictions remain until their own duration expiry

### Requirement: Controller-aware duration state
The system SHALL represent durations relative to the controller of an affected object and evaluate their start and expiry against that controller's turns.

#### Scenario: Affected controller's next turn is tracked
- **WHEN** a generated effect targets an opposing character during their next turn
- **THEN** the duration state records or derives the affected controller so the effect is inactive during the current turn, active during that controller's next turn, and expired afterward

### Requirement: Post-zone-change provenance
The system SHALL preserve typed provenance linking a trigger or effect reference to the affected card after it changes zones, without treating that provenance as continued in-play object identity.

#### Scenario: Former object is not reused in play
- **WHEN** a banished card referenced by a trigger later enters play again
- **THEN** it receives a new in-play object lifetime while effects can still use the original zone-transition provenance only where the effect explicitly refers to that card

### Requirement: Additional ink allowance state
The system SHALL track normal inking turn-action use separately from direct effect-driven inkwell insertion and SHALL evaluate additional-ink permissions against the active player's current turn.

#### Scenario: Additional ink can be used once per applicable permission
- **WHEN** a player has already used the normal once-per-turn inking action and an active permission allows one additional card to be inked that turn
- **THEN** one additional normal inking action is legal and further normal inking is illegal unless another independent permission applies

#### Scenario: Direct insertion does not consume inking allowance
- **WHEN** an effect directly puts a card into the inkwell
- **THEN** that movement does not count as the normal inking turn action or consume additional-ink permission

### Requirement: Inkwell state movement
The system SHALL support atomic movement into the inkwell with explicit facedown visibility and ready or exerted state while preserving card-instance identity and zone uniqueness.

#### Scenario: Exerted ink cannot immediately pay
- **WHEN** a card enters the inkwell exerted through an effect
- **THEN** it remains in the inkwell facedown and cannot be exerted again for ink until a legal ready transition occurs

### Requirement: Reveal visibility provenance
The system SHALL record which cards were revealed, by which effect, and to which visibility scope so public and private views can be derived without exposing unrelated hidden information.

#### Scenario: Hidden look does not become public
- **WHEN** an effect privately inspects cards without revealing them
- **THEN** public views do not expose those card identities, while authorized private views and event provenance preserve the inspection outcome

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

### Requirement: Per-turn challenged-defender record
The system SHALL record the defender of each declared challenge in a per-turn set on game state, cleared when the turn advances, observable by the challenged-this-turn state filter.

#### Scenario: A challenge declaration records the defender
- **WHEN** the turn machine commits a challenge declaration
- **THEN** the challenged character's object is in the per-turn defender set

#### Scenario: The turn advance clears the set
- **WHEN** the active player and turn counter advance
- **THEN** the defender set is empty before the new turn's actions

### Requirement: Challenge context on proposed damage facts
The system SHALL attach the challenge's participant instances to the facts of every challenge-damage proposal, and SHALL leave the context absent on effect-initiated damage proposals, so challenge-gated conditions distinguish the challenge's damage step from effect damage that merely happens during a challenge.

#### Scenario: Challenge damage proposals carry the participants
- **WHEN** the challenge process proposes each side's damage to the replacements
- **THEN** both proposals carry the challenger and defender object instances

#### Scenario: Effect damage during a challenge carries no context
- **WHEN** an effect deals damage while a challenge is in progress
- **THEN** the effect's proposal carries no challenge context, and a challenge-gated rewrite does not apply to it

### Requirement: Play paths honor the printed entry marker
The system SHALL apply a played character's printed enters-play-exerted marker as an enter-play state in both play paths — the turn machine's hand and Shift plays and the resolver's effect-initiated plays — after Shift inheritance and before the played-card event makes the entry observable, without firing an exert event and without changing drying or the ready step.

#### Scenario: A hand play enters exerted
- **WHEN** a character carrying the marker is played from the hand
- **THEN** the character enters play exerted and drying, and no exert event is recorded for the entry

#### Scenario: A shift entry exerts a ready stack
- **WHEN** a character carrying the marker is played onto a ready stack with Shift
- **THEN** the stack is exerted after the shift completes

#### Scenario: The ready step still readies the character
- **WHEN** the turn advances after a marker character entered play exerted
- **THEN** the ready step readies it like any other exerted character

#### Scenario: An effect play honors the printed marker
- **WHEN** an effect plays a character carrying the marker
- **THEN** the character enters play exerted unless the effect already exerts it

#### Scenario: A plain play without the marker is unaffected
- **WHEN** a character without the marker is played
- **THEN** it enters play ready as before

### Requirement: Permission-grant modifiers
The system SHALL track generated permission grants on in-play objects with rule-modifier duration semantics, in a registry distinct from preventions, observable by the challenge legality checks.

#### Scenario: An active grant waives the exerted-defender requirement
- **WHEN** the challenger carries an active challenge-ready-characters grant
- **THEN** a ready opposing character is a legal challenge target

#### Scenario: Ready bodyguards count as available under the grant
- **WHEN** the challenger carries the grant and the challenged player controls a ready Bodyguard
- **THEN** that Bodyguard satisfies the Bodyguard limiter

### Requirement: Binding snapshots on generated effects
The system SHALL store the bindings a created trigger carries on its generated effect and on the queued trigger's context, so the snapshot survives into a later turn's resolution.

#### Scenario: The snapshot survives past the creating resolution
- **WHEN** the creating effect finishes and the trigger queues during a later end-of-turn phase
- **THEN** the queued trigger resolves with the creation-time bindings seeded into its resolution context

### Requirement: Departure provenance names the departed object
The system SHALL record the departed object identifier on departure events for single-card moves out of play, matching the whole-object move path, so provenance scans can find a leaving card's abilities.

#### Scenario: An effect move out of play names the object
- **WHEN** an effect moves a character from play to a hand
- **THEN** the recorded departure event names the character's object as its source

### Requirement: Query references to a dissolved source degrade to no match
The system SHALL resolve card-query references (such as `exclude: Source`) against a dissolved source object as an empty card set instead of erroring, while scalar reads with no empty answer (`Stat`, `DamageOn`) keep failing loudly.

#### Scenario: A post-banishment trigger excludes its dissolved source
- **WHEN** a trigger resolving after its source was banished evaluates a query carrying `exclude: Source`
- **THEN** the reference contributes an empty exclusion set and the query matches the remaining cards without error

#### Scenario: A scalar read of a dissolved source still fails loudly
- **WHEN** an expression reads `Stat` or `DamageOn` of a reference whose source object has dissolved
- **THEN** evaluation raises an error rather than silently returning zero
