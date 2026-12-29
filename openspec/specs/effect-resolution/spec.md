# effect-resolution Specification

## Purpose

Executes typed card effects with explicit continuations and official ordering for choices, nested actions, game-state checks, triggers, the bag, durations, and replacements.

## Requirements

### Requirement: Explicit resolution continuations
The system SHALL resolve effects through explicit continuations for effect work, nested actions, payments, choices, bag barriers, and official checkpoints rather than unrestricted recursion.

#### Scenario: Deep nested effect terminates deterministically
- **WHEN** an effect causes another card or ability to be played and that nested process creates further effects
- **THEN** each continuation is scheduled explicitly and resolution completes deterministically without unbounded call recursion

#### Scenario: Payment continuation is explicit
- **WHEN** an effect waits for a payment-dependent clause
- **THEN** the resolver continues only after successful payment or records the defined failure outcome

### Requirement: Sequential resolution does as much as possible
The system SHALL resolve sequential clauses in written order, allowing one clause to fail or have no effect while independent clauses continue where the rules allow.

#### Scenario: Failed clause does not stop independent clauses
- **WHEN** an early clause has no legal target
- **THEN** that clause resolves with no effect and later independent clauses still resolve

#### Scenario: Dependent clause follows its condition
- **WHEN** a later clause depends on the outcome of an earlier clause
- **THEN** it uses the earlier clause’s actual outcome rather than assuming success

### Requirement: Typed player choices
The system SHALL validate card, player, name, mode, cost-branch, bag-ability, ordering, and mulligan choices and SHALL offer only legal options where applicable.

#### Scenario: No legal mandatory target
- **WHEN** a mandatory choice has no legal candidate
- **THEN** that portion resolves with no effect according to the rules and is not treated as an illegal command

#### Scenario: Illegal choice is rejected
- **WHEN** a chooser submits an option outside the legal set
- **THEN** the choice is rejected without changing state or consuming the effect step

### Requirement: Game-state check fixpoints
The system SHALL perform game-state checks only at official checkpoints, apply all results found in a check, queue resulting triggers without resolving them, and repeat until no new condition is found.

#### Scenario: Transient lethal damage does not banish early
- **WHEN** internal damage calculation briefly creates lethal damage before the final state of the batch is known
- **THEN** no banish result is applied until the official game-state checkpoint observes a stable condition

#### Scenario: Check results queue but do not resolve
- **WHEN** a game-state check finds a condition whose result creates a triggered ability
- **THEN** the trigger is queued and waits for the applicable resolution barrier

### Requirement: Bag resolution order
The system SHALL implement the bag as a per-player, unordered pending set in which the active player chooses one of their own abilities, fully resolves it, continues while they still have abilities, and then passes the bag in turn order.

#### Scenario: Active player chooses order among own abilities
- **WHEN** one player has multiple pending abilities in the bag
- **THEN** that player chooses which of their own abilities to resolve first

#### Scenario: Bag passes in turn order
- **WHEN** the current player has no remaining pending abilities
- **THEN** the bag passes to the next player in turn order until no player has pending abilities

#### Scenario: New trigger joins a later bag check
- **WHEN** resolving one ability creates a new trigger before the bag is empty
- **THEN** the new trigger joins the applicable pending set and is resolved according to the bag process

### Requirement: Phased per-player execution
The resolution machine SHALL execute phased per-player effects phase by phase, completing one phase for all players in turn order before any player begins the next phase, with each player’s continuation tracked explicitly.

#### Scenario: Resolver completes each phase in turn order
- **WHEN** a phased per-player effect applies to multiple players
- **THEN** the resolver schedules phase-one continuations for all players in turn order before any phase-two continuation begins

### Requirement: Nested action timing
The system SHALL resolve a nested action’s effect after its parent effect completes but before older bag triggers, using explicit bag barriers.

#### Scenario: Nested play waits for parent
- **WHEN** an effect plays a card and the parent effect still has later clauses
- **THEN** the played card’s process waits until the parent effect finishes before its effects resolve

#### Scenario: Nested action precedes older triggers
- **WHEN** a nested action completes while older triggers are still pending
- **THEN** its resulting effects resolve before those older pending triggers unless official rules say otherwise

### Requirement: Trigger lifecycle
The system SHALL queue trigger candidates, evaluate guards at trigger time, evaluate resolution conditions at resolution time, track usage receipts, and support floating and delayed triggers independent of their source card’s presence in play.

#### Scenario: Guard and resolution condition are distinct
- **WHEN** a trigger passes its guard but its resolution condition is false when it resolves
- **THEN** it resolves according to the resolution-time condition rather than being discarded retroactively as an illegal trigger

#### Scenario: Floating trigger survives source leaving play
- **WHEN** a floating trigger’s source card leaves play before the trigger condition occurs
- **THEN** the trigger remains active if its duration and rules require it

### Requirement: Duration expiry
The system SHALL expire effects and modifiers at duration checkpoints during resolution, before game-state checks, so post-expiry state drives state-based results.

#### Scenario: Expiry precedes the game-state check
- **WHEN** a duration ends during or before effect resolution
- **THEN** the expired effects are swept at the duration checkpoint before the game-state check evaluates state-based results

#### Scenario: Condition duration ends when condition stops
- **WHEN** a duration is tied to a condition and the condition stops being true
- **THEN** the effect ends at the applicable checkpoint without silently remaining active

### Requirement: Replacements rewrite before events occur
The system SHALL apply replacement effects to proposed events before they occur, with self-replacement first, affected-player choice among applicable replacements, one application per event, no duplicate stacking, and partial replacement that preserves unaffected parts.

#### Scenario: Replacement is not an undo
- **WHEN** a replacement modifies a proposed event
- **THEN** resulting triggers and history reflect the modified event rather than an original event followed by a reversal

#### Scenario: Partial replacement preserves the rest
- **WHEN** a replacement rewrites only part of an effect or event
- **THEN** unaffected portions continue as originally defined

### Requirement: Node-scoped replacement application
The system SHALL scope partial replacement to a specific effect or event node, so replacements can rewrite nodes that are not pure values while sibling nodes continue unchanged.

#### Scenario: Non-value node is rewritten without losing siblings
- **WHEN** a replacement targets one action clause of a multi-clause effect
- **THEN** only that node is rewritten and the sibling clauses execute as originally defined

### Requirement: No card-specific resolution logic
The system SHALL implement resolution through general primitives and SHALL fail loudly when a configured effect requires an unsupported capability rather than adding a branch on a card identity.

#### Scenario: Card identity is not a resolution branch
- **WHEN** a new card uses an existing pattern
- **THEN** it resolves through shared effect primitives without a runtime match on its card ID

#### Scenario: Unsupported effect fails clearly
- **WHEN** resolution reaches an unimplemented effect capability
- **THEN** it reports a stable unsupported-behavior error rather than treating the effect as no-op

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

### Requirement: Generated payment modifiers resolve dynamically
The system SHALL apply payment modifiers created by effects to later eligible plays for their configured duration and consumption rules without rewriting declared costs.

#### Scenario: Next-play reduction applies once
- **WHEN** an effect creates a one-cost reduction for the next matching card played this turn and that card is played
- **THEN** the quoted amount paid is reduced for that play, the declared cost remains unchanged, and the modifier is consumed

#### Scenario: Free play ignores combinable-cost ambiguity
- **WHEN** an effect allows a card to be played for free
- **THEN** the play follows the free-play payment rules rather than combining the free permission with another alternate cost

### Requirement: Floating and delayed triggers resolve independently
The system SHALL create, preserve, and resolve floating or delayed triggers generated by effects even when their source object leaves play before the trigger event or resolution time.

#### Scenario: Floating trigger creates repeated instances
- **WHEN** an effect creates a floating trigger for a specified duration and the trigger condition occurs multiple times during that duration
- **THEN** each occurrence adds an independent triggered-ability instance to the bag according to normal bag timing

#### Scenario: End-of-turn delayed trigger survives source removal
- **WHEN** an effect creates a trigger for a later turn phase and its source leaves play before that phase
- **THEN** the generated trigger still evaluates and resolves according to its configured duration and resolution condition

### Requirement: Applied and continuous statics remain distinct
The system SHALL distinguish generated static effects that apply to objects present at resolution from continuous static effects that affect a game rule, game state, or later-entering cards within their target scope.

#### Scenario: Applied modifier does not affect later objects
- **WHEN** a resolved effect gives matching characters a characteristic modifier for a duration and another matching character enters play afterward
- **THEN** the later-entering character does not receive that applied modifier

#### Scenario: Continuous game-rule effect affects later objects
- **WHEN** a resolved effect establishes a continuous rule restriction for a duration and an object within its scope enters play afterward
- **THEN** the continuous restriction applies to that object as it enters play

### Requirement: Rule modifiers are enforced at legality seams
The system SHALL enforce typed quest, challenge, readying, and related rule modifiers at the rules-defined point where the corresponding action or transition is declared or performed.

#### Scenario: Quest prevention blocks declaration
- **WHEN** an active rule modifier prevents a character from questing
- **THEN** the quest declaration legality check rejects that character even if it is dry, ready, and otherwise legal

#### Scenario: Challenge prevention blocks declaration
- **WHEN** an active rule modifier prevents a character from challenging or prevents a declared challenger-target pair
- **THEN** the challenge requirements and limiters check rejects the declaration before the challenging character is exerted

#### Scenario: Ready prevention blocks ready transition
- **WHEN** an active rule modifier prevents affected characters from readying at the start of their controller's next turn
- **THEN** those characters remain exerted through that ready step while unaffected objects ready normally

### Requirement: Relational challenge limiters evaluate the declared pair
The system SHALL evaluate challenge restrictions that depend on both participants against the declared challenging object and challenged object before the challenge occurs.

#### Scenario: Protected characters reject low-cost challengers
- **WHEN** a continuous challenge limiter protects configured characters from challengers below a printed-cost bound
- **THEN** a low-cost character cannot legally declare those protected characters as targets while it may still challenge unprotected legal targets

### Requirement: Object-aware and controller-aware duration expiry
The system SHALL expire generated effects whose duration depends on a referenced object or player when the configured boundary occurs, including durations relative to the affected object's controller.

#### Scenario: Their-next-turn duration uses affected controller
- **WHEN** an effect applies to an opposing character during their next turn
- **THEN** the duration begins and expires relative to that character controller's next turn rather than automatically using the effect controller's opponent or the current active player

#### Scenario: Next-turn modifier expires at its boundary
- **WHEN** a modifier is configured to affect an object until the end of the next turn or while a referenced object remains in play
- **THEN** it stops applying at the first qualifying expiry checkpoint and later characteristic calculation uses unmodified or remaining active modifiers only

### Requirement: Trigger participant references resolve from provenance
The system SHALL resolve references to triggering cards, challenge participants, and triggering players from event provenance rather than inferring them from controller, zone, or card name.

#### Scenario: Defender-trigger chooses challenging player
- **WHEN** a source character is challenged and its triggered effect instructs the challenging player to perform an action
- **THEN** the player performing that action is the player who declared the challenge

#### Scenario: Banished card reference follows zone transition
- **WHEN** a triggered ability refers to the card banished by its triggering event
- **THEN** resolution can select that card in its destination zone when instructed while preserving provenance that it is no longer the former in-play object

### Requirement: Owner-relative movement resolution
The system SHALL resolve typed owner-relative movement operations using the affected card owner's zones, including owner-relative deck insertion or shuffle.

#### Scenario: Card shuffles into owner's deck
- **WHEN** an effect controlled by one player shuffles a card owned by another player into its player's deck
- **THEN** the card enters the owner's deck and the owner performs the physical shuffle decision prescribed by the rules rather than the effect controller's deck being modified

### Requirement: Reveal-aware movement resolution
The system SHALL apply configured reveal semantics during card selection and zone movement and SHALL record reveal provenance separately from the destination's default visibility.

#### Scenario: Revealed card becomes appropriately public
- **WHEN** an effect reveals a card and moves it to another zone
- **THEN** public views reflect the official visibility resulting from that reveal and movement, while non-revealed hidden cards remain hidden

### Requirement: Replacement applicability sees the proposed event
The replacement pipeline SHALL evaluate each stored replacement's applicability condition with the facts of the event node about to occur in scope, derived from the clause itself, and SHALL make those facts available to the chosen rewrite while it executes.

#### Scenario: A damage-redirect replacement applies to a matching proposed damage node
- **WHEN** a clause is about to deal damage to a character of the replacement's controller and a stored replacement's predicate matches that proposed event
- **THEN** the pipeline offers the replacement for application before the node executes

#### Scenario: The rewritten clause reads the proposed amount
- **WHEN** the affected player accepts a replacement whose rewrite removes "that much" damage
- **THEN** the rewrite resolves the proposed amount from its context and removes it from the rewritten target

#### Scenario: Non-damage nodes propose no facts
- **WHEN** the clause about to execute records no damage-shaped event
- **THEN** no proposed-event facts are in scope and proposed-event predicates do not match

### Requirement: Per-player optional effects ask the iterated player
The system SHALL offer an optional clause inside per-player iteration to the player currently being iterated, so wordings such as "each player may draw a card" give every player their own decision.

#### Scenario: Each player decides independently
- **WHEN** an optional iterated draw resolves inside per-player iteration over two players
- **THEN** each player is asked in turn order, and a decline by one player does not decide the other

#### Scenario: The iterating controller no longer decides for others
- **WHEN** the first player declines
- **THEN** the second player still receives their own choice

### Requirement: Damage-removal prevention

The system SHALL refuse proposed damage removal against an object protected by an active damage-removal prevention, on every removal path, without mutating state.

#### Scenario: Protected object keeps its damage
- **WHEN** a heal or removal effect targets a protected object
- **THEN** the removal is refused and the damage counters are unchanged

#### Scenario: Refusal is observable
- **WHEN** a removal is refused by prevention
- **THEN** no damage-removed event is recorded for the refused amount

#### Scenario: Unprotected objects are unaffected
- **WHEN** the same effect targets an unprotected object
- **THEN** the removal resolves normally

### Requirement: Dependent effects read the payment bindings their cost declared
The system SHALL seed a PayThen clause's dependent effect with the payment
bindings the cost's bound leaves declared, so a dependent clause reads the
resources its own payment recorded; a paid card that left play is read through
its recorded last-known detail (CR 6.7.7).

#### Scenario: The dependent clause reads the bound banish payment
- **WHEN** a PayThen clause pays a bound banish cost and its dependent effect
  reads the binding through a payment reference
- **THEN** the read answers from the banished card's recorded last-known
  characteristics, and the banished card itself is no longer in play

#### Scenario: The activation seam seeds the same bindings
- **WHEN** an activated ability pays a bound banish cost
- **THEN** the ability's effect reads the binding the cost declared, seeded
  from the payment plan exactly as the PayThen path seeds it from the record

#### Scenario: A reference the cost never declared fails loudly
- **WHEN** an effect reads a payment binding no cost leaf declared
- **THEN** validation rejects the definition, and a runtime read fails with a
  typed error instead of resolving to a default
