# expression-language Specification

## Purpose
Defines the typed expression vocabulary and evaluation semantics that card definitions use to describe choices, references, values, conditions, effects, abilities, triggers, durations, and event history without card-specific runtime behavior.

## Requirements

### Requirement: Typed expression vocabulary
The system SHALL express card behavior through typed selections, references, values, conditions, effects, ability kinds, triggers, durations, and event queries, with distinct expression families that are not interchangeable.

#### Scenario: Ordered effects are not cost composition
- **WHEN** a card definition uses an ordered effect sequence
- **THEN** it is evaluated in written order and cannot be interpreted as an unordered collection of payment obligations

#### Scenario: Unsupported expression fails loudly
- **WHEN** a card definition reaches an expression variant the runtime does not support
- **THEN** validation or execution reports a clear typed error and the effect is not silently treated as having no outcome

### Requirement: Selection scope and quantities
The system SHALL model card, player, name, mode, cost-branch, stack-entry, counter, ordering, and hidden-card selections with a query, quantity, chooser, visibility, and distinctness constraints where applicable.

#### Scenario: Distinct targets within one selection
- **WHEN** one selection asks for up to two characters
- **THEN** the same card instance cannot be chosen twice to satisfy that selection

#### Scenario: Separate selections are independent
- **WHEN** an ability contains two separate choices that both resolve to the same legal object
- **THEN** each choice is evaluated independently and may select that same object unless a rule says otherwise

#### Scenario: Aggregate selection constraint
- **WHEN** a selection allows any number of characters but requires a total configured cost of six or more
- **THEN** legal choices are rejected or accepted as a complete set based on the aggregate constraint, not card by card

#### Scenario: Optional zero selection
- **WHEN** an up-to selection permits zero objects and the chooser selects none
- **THEN** zero is a legal outcome and the rest of the effect resolves according to its rules

### Requirement: Reference-derived name matching
The system SHALL support name matching derived from a bound reference, so a query can match a card whose any-name set intersects the any-name set of a bound card in addition to direct printed-name and any-name modes.

#### Scenario: Dual-named reference drives a later query
- **WHEN** an effect queries for a card sharing any name with a bound dual-named character
- **THEN** cards matching any of the bound card’s listed names are legal matches, and the combined printed name is never parsed to derive them

### Requirement: Typed references
The system SHALL provide lexical, typed references for the effect source, controllers, triggering objects and players, bound selections, affected objects, remaining groups, payments, stack cards, and last-known information.

#### Scenario: Reference survives a zone change
- **WHEN** a referenced card moves to a new zone before a later clause resolves
- **THEN** the later clause follows the same card instance or uses explicit last-known information according to the official rule, instead of losing the reference merely because its location changed

### Requirement: Selected versus affected objects
The system SHALL expose both selected objects and objects that were actually affected by a completed effect step.

#### Scenario: Optional action succeeds but has no game effect
- **WHEN** a player chooses a legal target and the exert action resolves without changing its state
- **THEN** the selected-object binding and the successfully-affected binding remain distinguishable, and a later clause that requires the exerted state uses the latter

#### Scenario: The rest excludes later removals
- **WHEN** an earlier group is formed and some objects are subsequently removed from it
- **THEN** a later “the rest” reference resolves to the earlier group minus the objects no longer in that group

### Requirement: Value timing categories
The system SHALL distinguish current-state values, values resolved once, continuous values, and historical event-derived values, and SHALL evaluate each category at the time its semantics require.

#### Scenario: Resolved-once support amount
- **WHEN** a support-like ability resolves and its amount is calculated
- **THEN** later changes to the source strength do not change the already-stored amount

#### Scenario: Continuous strength bonus
- **WHEN** a static ability grants strength for each card in a player’s hand and the hand size changes
- **THEN** the effective strength is recalculated from the current hand size while the modifier applies

#### Scenario: Historical event condition
- **WHEN** an effect asks whether a kind of card was played earlier this turn
- **THEN** the answer is derived from recorded event provenance rather than current game state alone

### Requirement: Signed characteristic preservation
The system SHALL preserve raw signed characteristic values while applying modifiers and SHALL apply gameplay clamping only to effective values.

#### Scenario: Later bonus restores effective value
- **WHEN** a character has printed strength two, a raw reduction to negative three, and then receives a later bonus that makes the raw value positive
- **THEN** the effective value follows the preserved raw calculation and does not remain clamped at zero from the earlier intermediate state

### Requirement: Condition algebra and independent triggers
The system SHALL support Boolean composition of predicates where a compound condition is intended and SHALL keep multiple independent trigger conditions distinct from one compound event predicate.

#### Scenario: Compound trigger requires its whole predicate
- **WHEN** a trigger condition is defined as one compound event predicate
- **THEN** the ability triggers only when the complete predicate is satisfied

#### Scenario: Alternative triggers are independent
- **WHEN** an ability has two alternative trigger conditions and either occurs
- **THEN** each occurrence creates its own trigger opportunity according to the trigger expression

### Requirement: Ordered effect execution
The system SHALL resolve sequential effect clauses in written order, doing as much as possible for each clause, while allowing cost-gated clauses to depend on successful payment.

#### Scenario: Later clause follows an earlier cost
- **WHEN** a sequence says to pay a cost and then perform an action if that cost was paid
- **THEN** the dependent action does not occur when the cost cannot be paid, while independent clauses elsewhere in the ability still resolve where the rules allow

### Requirement: Phased per-player iteration
The system SHALL support per-player effect iteration with an explicit phase list, where each phase is completed by every player in turn order before any player begins the next phase.

#### Scenario: Phase completes across all players first
- **WHEN** a per-player effect defines two phases and applies to multiple players
- **THEN** all players resolve phase one in turn order before any player resolves phase two

### Requirement: Per-player binding groups
The system SHALL collect per-player effect outcomes into typed groups that aggregate by player and support owner-relative destinations.

#### Scenario: Per-player outcomes aggregate
- **WHEN** a per-player effect binds an outcome for each participating player
- **THEN** the resulting group can be aggregated by player, such as summing or taking the maximum across per-player values

#### Scenario: Owner-relative destinations resolve per player
- **WHEN** a per-player effect moves each player’s cards to that player’s own zone
- **THEN** each player’s cards move to that player’s destination rather than a single shared zone

### Requirement: Optional and modal outcomes
The system SHALL expose explicit outcomes for optional effects and typed mode selections for modal effects.

#### Scenario: Optional outcome is not only success or decline
- **WHEN** a player accepts an optional clause that resolves without changing game state
- **THEN** the recorded outcome distinguishes that accepted-but-ineffective result from declining the option

#### Scenario: Modal choice controls clauses
- **WHEN** a modal effect permits one or more modes within its configured quantity
- **THEN** only the selected mode clauses resolve, and the mode choice is available as typed context to dependent effects

### Requirement: Ability categories
The system SHALL model triggered, activated, static, and replacement abilities as distinct categories with their own timing and application behavior.

#### Scenario: Triggered ability waits for its trigger
- **WHEN** a triggered ability’s trigger condition occurs
- **THEN** the ability is queued according to trigger timing rather than immediately replacing or rewriting the event

#### Scenario: Replacement rewrites a proposed event
- **WHEN** an applicable replacement effect exists for a proposed event
- **THEN** the event is rewritten before it occurs and cannot be implemented as a post-event undo

### Requirement: Trigger timing distinctions
The system SHALL distinguish trigger guards, resolution conditions, usage receipts, floating triggers, and delayed triggers, and SHALL check once-per-resolution usage after successful full resolution rather than merely at queue time.

#### Scenario: Guard blocks queueing
- **WHEN** a trigger event occurs while the ability’s guard condition is false
- **THEN** the ability is not added to the pending trigger set

#### Scenario: Resolution condition is checked late
- **WHEN** a trigger is queued and its resolution condition becomes false before the ability resolves
- **THEN** the ability resolves according to its resolution condition, not according to the state present when it was queued

#### Scenario: Usage requires successful resolution
- **WHEN** an ability marked once per turn enters the pending set but does not successfully resolve
- **THEN** it does not consume its usage receipt solely by having been queued

### Requirement: Observable usage exhaustion
The system SHALL resolve a trigger whose once-per-turn or once-per-resolution receipt is already spent with an explicit no-effect outcome that is distinct from not triggering and from declining an optional effect.

#### Scenario: Spent receipt resolves observably
- **WHEN** a trigger event occurs for an ability whose usage receipt is already exhausted
- **THEN** the ability resolves with an observable exhausted-usage no-effect outcome, consumes no new receipt, and is not recorded as a declined optional choice

### Requirement: Conditional value evaluation
The system SHALL provide a typed conditional value source that selects between two value branches based on a condition, for use in any position that expects a value, and SHALL keep it distinct from the effect-level conditional expression.

#### Scenario: Parameter branches on a condition
- **WHEN** an effect parameter such as a destination or count is expressed as a conditional value
- **THEN** the condition is evaluated when the value is needed and the selected branch’s value is used

#### Scenario: Conditional value yields only a value
- **WHEN** a conditional value appears in a value position
- **THEN** it yields the selected branch’s value only and cannot execute effect clauses

### Requirement: Typed durations
The system SHALL represent indefinite, turn-scoped, condition-scoped, consumption-based, and event-scoped durations as distinct expiry semantics, and a generated effect SHALL be able to outlive the card that generated it.

#### Scenario: Generated effect outlives its source
- **WHEN** a card that created a floating trigger or delayed effect leaves play before the effect occurs
- **THEN** the generated effect continues to exist under its own duration rather than disappearing as a field of the source card

#### Scenario: Turn effect expires at the official checkpoint
- **WHEN** an effect is scheduled to end at end of turn
- **THEN** its expiry occurs at the official end-of-turn checkpoint and any triggers caused by expiry are queued there

### Requirement: Typed keywords and granted abilities
The system SHALL represent keywords as typed instances with parameters and SHALL support granted complete abilities through stable ability references rather than parsing printed text.

#### Scenario: Non-numeric keyword does not stack
- **WHEN** two effects grant the same non-numeric keyword to one object
- **THEN** only one applies, and the longer-duration instance determines when that granted keyword ends

#### Scenario: Granted ability is executable
- **WHEN** a card grants a complete quoted ability to another object
- **THEN** the granted ability uses a stable ability reference and remains executable according to its own ability category

### Requirement: Event query provenance
The system SHALL answer event-derived expressions from event records that include kind, source, cause, controller, affected objects, zone transitions, payment context, and turn ordering.

#### Scenario: Payment purpose is queryable
- **WHEN** an effect asks whether an ink resource was used to play a card rather than removed for another purpose
- **THEN** the event query returns the correct answer based on the recorded payment purpose

#### Scenario: Same visible zone change has distinct causes
- **WHEN** one card is discarded and another is moved to the discard zone without being discarded
- **THEN** event history distinguishes the two causes

### Requirement: Golden expression matrix gate
The system SHALL prove the expression model against the documented high-risk official interactions before runtime behavior is expanded beyond the expression proof, and each golden case SHALL include official text, expression sketch, event trace, expected outcome, official reference, and regression scenario.

#### Scenario: Golden cases require no card-specific code
- **WHEN** the golden expression matrix is reviewed for the documented high-risk interactions
- **THEN** every case can be expressed through the shared vocabulary and none requires a runtime branch on a card identifier

#### Scenario: Golden matrix blocks premature expansion
- **WHEN** a runtime change adds behavior before the required golden cases are proven
- **THEN** the change is rejected until the matrix demonstrates the expression model supports those interactions

### Requirement: Set 1 trigger event vocabulary
The system SHALL represent Set 1 trigger events for playing cards of configured kinds, classifications, printed names, or printed-cost bounds, and for cards being banished generally or in challenges, as typed event predicates rather than text parsing.

#### Scenario: Play-kind trigger matches the played card
- **WHEN** a trigger predicate is configured for playing a character, item, action, or configured subset of those cards
- **THEN** only matching play events create trigger opportunities

#### Scenario: Cost-filtered play trigger uses printed cost
- **WHEN** a trigger predicate requires a played character to have a configured printed-cost ceiling
- **THEN** a card qualifies or fails to qualify by its printed cost regardless of payment modifiers or whether it was played for free

#### Scenario: Challenge-banish trigger preserves provenance
- **WHEN** a character is banished in a challenge
- **THEN** a trigger predicate can distinguish that banishment from other banishments and expose the affected card and challenge participants through event provenance

#### Scenario: General banishment trigger matches configured scope
- **WHEN** a trigger predicate is configured for a card or character being banished with ownership, source, classification, or name filters
- **THEN** banishments from any legal cause matching those filters create trigger opportunities unless the predicate explicitly requires challenge provenance

### Requirement: Independent trigger clauses
The system SHALL represent multiple independent trigger clauses that share one effect as separate trigger opportunities, without requiring every listed condition to occur.

#### Scenario: Either trigger clause fires
- **WHEN** an ability is configured with one trigger for playing its source and another trigger for the source questing
- **THEN** either event independently creates a trigger opportunity for the shared effect

### Requirement: Challenge participant precision
The system SHALL represent challenge trigger and participant filters using the declared roles established during the Challenge Declaration step: challenging character, challenged object, challenging player, and challenged player.

#### Scenario: Defender-side challenge trigger matches
- **WHEN** a trigger is configured for the source character being challenged
- **THEN** it occurs when the source is chosen as the challenged object and not merely when the source challenges another object

#### Scenario: Challenger participant is referenceable
- **WHEN** an effect triggered by a challenge refers to the challenging character or challenging player
- **THEN** the reference resolves from challenge provenance independently of the source object's controller

### Requirement: Post-zone-change card references
The system SHALL represent references to cards that caused or were affected by a trigger even after those cards leave play, while preserving the distinction between the former in-play object and the card in its new zone.

#### Scenario: Banished triggering card can be returned
- **WHEN** a trigger refers to a character banished by the triggering event and an effect returns that card to a player's hand
- **THEN** the reference follows the card through the configured zone transition without treating it as the same in-play object

### Requirement: Source-aware static targets
The system SHALL provide a typed way for a static ability to target its own source object without matching same-name copies or parsing the source card's name.

#### Scenario: Two copies remain independent
- **WHEN** two copies of the same static-ability card are in play
- **THEN** each copy's source-aware modifier applies to its own object only and neither copy is modified by the other's source target

### Requirement: Cost-bounded card queries
The system SHALL support card-query constraints comparing configured printed-cost values so effects can select cards with cost at most, at least, equal to, or within configured bounds.

#### Scenario: Cost ceiling filters candidates
- **WHEN** an effect may choose a card with cost two or less
- **THEN** candidates with cost three or more are illegal while every otherwise matching card with cost two or less remains legal

#### Scenario: Payment does not rewrite cost
- **WHEN** a payment modifier reduces the amount paid for a card or a card is played for free
- **THEN** cost-based candidate filtering and cost-based trigger matching continue to use the card's printed cost

### Requirement: Generated ongoing operation vocabulary
The system SHALL represent payment modifiers, floating triggers, delayed triggers, continuous modifiers, applied modifiers, rule modifiers, and any later-discovered Set 1 replacement-shaped behavior as typed generated operations with explicit scope, duration, source, and provenance.

#### Scenario: Generated operation retains provenance
- **WHEN** an effect creates an ongoing operation that applies later in the turn or game
- **THEN** the operation carries typed source, controller, creation event, target scope, and duration information sufficient for later evaluation and audit

#### Scenario: Unsupported generated operation fails loudly
- **WHEN** a configured generated operation cannot be represented or evaluated
- **THEN** validation or resolution reports the unsupported primitive rather than silently treating the originating card text as absent

### Requirement: Rule modifier vocabulary
The system SHALL represent effects that permit or prevent questing, challenging, readying, or other rules-governed actions as typed rule modifiers rather than numeric characteristics or card-specific branches.

#### Scenario: Rule modifier carries target and duration
- **WHEN** an effect states that a character can't quest during a specified duration
- **THEN** the expression records the affected permission, target scope, condition, and duration in typed data

#### Scenario: Ready prevention is typed
- **WHEN** an effect states that characters don't ready at the start of their next turn
- **THEN** the expression records a typed readying prevention scoped to the affected objects and controller-aware duration

### Requirement: Relational legality limiter vocabulary
The system SHALL represent legality restrictions that depend on the relationship between a proposed actor and target, including challenge restrictions filtered by either participant's characteristics.

#### Scenario: Challenger cost restricts challenge target
- **WHEN** a static ability prevents characters with cost below a configured bound from challenging protected characters
- **THEN** the expression can evaluate the challenging character's printed cost against the declared challenged object before the challenge becomes legal

### Requirement: Owner-relative operation vocabulary
The system SHALL represent zone operations whose destination or ordering is relative to the affected card's owner rather than the effect controller.

#### Scenario: Shuffle into owner's deck
- **WHEN** an effect shuffles a card into its player's deck
- **THEN** the typed effect identifies the deck owner from the affected card rather than assuming the effect controller's deck

### Requirement: Additional ink permission vocabulary
The system SHALL represent effects that increase the number of cards a player may put into the inkwell through the normal inking turn action as typed permission adjustments with explicit scope, condition, and duration.

#### Scenario: Additional inking is separate from direct insertion
- **WHEN** an effect allows an additional card to be put into the inkwell during a turn
- **THEN** the expression distinguishes that turn-action allowance from an effect that directly moves a card into the inkwell

### Requirement: Movement state and reveal vocabulary
The system SHALL allow typed zone-movement effects to specify destination readiness or exertion where the destination supports it and to specify whether moved or selected cards are revealed, independently of destination visibility defaults.

#### Scenario: Exerted inkwell movement is explicit
- **WHEN** card text moves a card into the inkwell facedown and exerted
- **THEN** the effect vocabulary records both the facedown visibility and exerted state rather than relying on a card-specific exception

#### Scenario: Reveal is explicit
- **WHEN** card text reveals a card while moving it or as part of its selection
- **THEN** the typed effect records that reveal so public visibility can be derived without inferring it from the move destination alone

### Requirement: Named reusable selectors
The system SHALL provide a closed set of named selectors that expand to card queries at load time and SHALL give the expanded query identical semantics to its explicit form.

#### Scenario: Named selector equals explicit query
- **WHEN** a card uses `OpposingCharacter` and an equivalent card uses `CardQuery(zone: Play, owner: Opponent, card_type: Character)`
- **THEN** both load to equal selections and resolve identically

#### Scenario: Unknown selector name is rejected
- **WHEN** a card references a selector name outside the closed set
- **THEN** loading fails with a diagnostic naming the selector rather than treating it as a custom query

### Requirement: Inline single-target selection
The system SHALL accept an inline selection as the target of a single-target effect and SHALL treat it as a binding used by exactly that effect, so that an explicit `bind` is required only when a selection is reused.

#### Scenario: Inline selection behaves like a bound selection
- **WHEN** an effect targets an inline selection and a second effect would otherwise bind and reference the same selection once
- **THEN** both resolve the same choice, events and outcome

#### Scenario: Reuse requires an explicit binding
- **WHEN** a later step references a selection that was only given inline
- **THEN** validation fails with a missing-binding diagnostic

### Requirement: Single ability condition with timing mode
The system SHALL give a triggered ability one condition plus a timing mode that states whether the condition is checked at trigger time, at resolution, or both.

#### Scenario: Intervening condition is checked twice
- **WHEN** an ability uses the intervening timing mode and the condition becomes false between queueing and resolution
- **THEN** the ability is queued but does not resolve its effect

#### Scenario: Trigger-time-only condition
- **WHEN** an ability uses the trigger-time mode and the condition is false when the trigger occurs
- **THEN** the ability is not queued, and later changes to the condition do not affect it

#### Scenario: Resolution-only condition
- **WHEN** an ability uses the resolution mode and the condition is false at trigger time but true at resolution
- **THEN** the ability is queued and resolves its effect

### Requirement: Several independent triggers on one ability
The system SHALL allow one triggered ability to list several trigger conditions and SHALL create an independent trigger opportunity for each occurrence of any of them.

#### Scenario: Play and quest both trigger the same ability
- **WHEN** Jasmine – Queen of Agrabah is played and later quests in the same game
- **THEN** CARETAKER triggers once for the play and once for the quest, each resolved independently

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

### Requirement: Challenge-defender proposed-event predicate
The system SHALL provide a replacement-`applies_to` predicate that requires the proposed event's challenge context to name the evaluating source in a given challenge role and the opposite role's object to match a card query, so wordings such as "whenever this character challenges a damaged character" gate a damage rewrite on the challenge's target.

#### Scenario: The role gate pins the source
- **WHEN** the predicate requires the challenger role and the proposed challenge names a different character as challenger
- **THEN** the predicate does not hold, including when the source is the challenge's defender

#### Scenario: The other-role query gates on the defender's state
- **WHEN** the predicate's query requires a damaged character and the proposed challenge's defender has no damage on it
- **THEN** the predicate does not hold

#### Scenario: The other-role query evaluates like a proposed victim
- **WHEN** the predicate's query carries an owner scope or filters
- **THEN** the owner scope resolves against the replacement's controller, a non-play zone never matches, and the full card query runs on the object's top card

#### Scenario: The predicate holds nothing without a source or context
- **WHEN** a generated replacement with no source object uses the predicate, or the proposed event carries no challenge context
- **THEN** the predicate does not hold instead of matching every challenge

#### Scenario: The predicate is valid only in a replacement's applies_to
- **WHEN** a challenge-defender predicate appears in a triggered-ability condition, a guard, or a static-ability condition
- **THEN** validation fails with the proposed-event-outside-replacement diagnostic

### Requirement: Enters-play-exerted static marker vocabulary
The system SHALL provide a static modifier that marks a character to enter play exerted. It is an entry state consumed by the play paths, not a continuous modifier: it has no effect while the card is in play. Validation SHALL reject the marker on non-character cards, and SHALL reject conditional or time-limited marker statics, because the play paths honor only the unconditional while-source-in-play form.

#### Scenario: The marker on a character is accepted
- **WHEN** a character carries an unconditional, while-source-in-play static with the marker
- **THEN** validation reports no diagnostic

#### Scenario: The marker on an action or item is rejected
- **WHEN** a non-character card carries the marker
- **THEN** validation fails with the character-only-operation diagnostic

#### Scenario: A conditional or time-limited marker is rejected
- **WHEN** the marker's static ability carries a condition or a duration other than while-source-in-play
- **THEN** validation fails with the invalid-entry-marker diagnostic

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

### Requirement: Inkwell event trigger
The system SHALL express "whenever a card is put into your inkwell" as a trigger watching the recorded ink event, scoped to whose inkwell accepts the card.

#### Scenario: Each ink triggers
- **WHEN** the source's controller puts any card into their inkwell
- **THEN** the trigger queues once per card inked

#### Scenario: Another player's inkwell does not trigger
- **WHEN** an opponent inks a card
- **THEN** a trigger scoped to your inkwell does not queue

### Requirement: Payment observation trigger
The system SHALL express "whenever you pay N {I} or less to play a card" as a trigger watching the recorded payment event, matching the paid resource kind and an amount bound.

#### Scenario: A cheap play triggers
- **WHEN** a player pays an amount within the bound to play a card
- **THEN** the trigger queues with the played card as provenance

#### Scenario: A costlier play does not trigger
- **WHEN** the paid amount exceeds the bound
- **THEN** the trigger does not queue

### Requirement: Move-to-location effects
The system SHALL express moving characters to a location as a typed effect with an optional free-move flag, and SHALL route it through the normal move flow so arrival triggers and move-cost rules apply.

#### Scenario: Paid move pays the cost
- **WHEN** an effect moves a character without free-move
- **THEN** the move cost is paid through the payment flow before the character arrives

#### Scenario: Free move still fires arrival
- **WHEN** an effect moves a character with free-move
- **THEN** no move cost is charged and location arrival triggers still resolve

#### Scenario: Invalid targets fail loudly
- **WHEN** an effect names a non-location destination or moves a non-character
- **THEN** validation rejects the definition

### Requirement: Once-per-turn trigger frequency
The system SHALL limit a triggered ability marked once-per-turn to one successful resolution per turn, per the trigger's controller, resetting at the turn boundary.

#### Scenario: The trigger fires once
- **WHEN** the trigger's event occurs twice in one turn and the ability resolved the first time
- **THEN** the second occurrence does not queue the ability

#### Scenario: The limit resets
- **WHEN** the next turn begins
- **THEN** the trigger can fire again

#### Scenario: A consumed event is not re-counted
- **WHEN** the event occurs a second time after the ability failed to resolve (its condition failed or its targets were gone)
- **THEN** the once-per-turn limit is not consumed by the failed occurrence

### Requirement: Player-ranking selection
The system SHALL rank players by the count of cards matching a counted query, offer the players tied for the maximum as the selection's candidates, and emit the winner set in turn order so tied rankings are deterministic.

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
The system SHALL bind the selected winner set as a players binding and let a per-player effect iterate it, so the ranked winners act through the pending-choice flow.

#### Scenario: Each winner discards
- **WHEN** a player-ranking selection binds its winner set and a per-player discard iterates the bound players
- **THEN** each winner chooses and discards from their own hand, and players outside the winner set do not act

### Requirement: Ranking scope validation
The system SHALL reject, at card-validation time, a ranking criterion whose counted query scopes its owner to a single player, and a player selection that carries no ranking criterion.

#### Scenario: A single-player ranking is rejected
- **WHEN** a ranking criterion's query scopes its owner to `You` or a bound player instead of `Any`
- **THEN** card validation reports `invalid-player-selection`

#### Scenario: A criterion-less player selection is rejected
- **WHEN** a player selection effect carries no ranking criterion
- **THEN** card validation reports `invalid-player-selection`, because a plain player selection has no candidate set to offer

### Requirement: Hand inkability modifier

The system SHALL express "cards in your hand count as having any ink type" as a static modifier characteristic scoped to the hand, honored wherever inkability is checked.

#### Scenario: Any card inks while held
- **WHEN** the modifier holds and a player inks a mismatched-ink card from hand
- **THEN** the ink action is legal

#### Scenario: Scope ends with the source
- **WHEN** the source leaves play or the condition expires
- **THEN** mismatched-ink cards in hand are no longer inkable

### Requirement: Player-scoped turn-boundary triggers

The system SHALL support turn-start and turn-end triggers scoped to a
player relative to the trigger's controller — your turn, each opponent's
turn, or any turn — through the documented `ControllerIsActive`
composition on the boundary trigger's queue condition rather than a scope
field on the trigger.

#### Scenario: Scoping composition
- **WHEN** a turn-boundary trigger's queue condition is
  `ControllerIsActive`, its negation, or absent
- **THEN** the trigger is scoped to the controller's turn, to each
  opponent's turn, or to any turn, respectively

#### Scenario: Your end step triggers
- **WHEN** the source's controller's end-of-turn phase begins
- **THEN** a trigger scoped to your turn queues

#### Scenario: Each opponent's end step triggers
- **WHEN** an opponent's end-of-turn phase begins
- **THEN** a trigger scoped to each opponent's turn queues once per
  opponent turn

#### Scenario: Other players' turns do not trigger a your-turn trigger
- **WHEN** an opponent's end-of-turn phase begins
- **THEN** a trigger scoped to your turn does not queue

### Requirement: Turn-boundary trigger conditions

The system SHALL compose turn-boundary triggers with conditions
evaluated when the trigger queues, including per-turn event counts and
negated counts read from the event log.

#### Scenario: Condition holds
- **WHEN** the boundary arrives and the condition (an exerted state, a
  board threshold, a per-turn count) holds
- **THEN** the ability queues

#### Scenario: Condition fails
- **WHEN** the boundary arrives and the condition does not hold
- **THEN** the ability does not queue

### Requirement: Challenge-defender-conditioned effects
The system SHALL provide a typed predicate that holds while the evaluated
object participates in the challenge currently in progress in a declared
role and the opposite participant matches a card query (CR 4.6.4-4.6.7,
CR 4.6.8), so a modifier or static can apply only while its subject
challenges — or is challenged by — a defender of a constrained kind.

#### Scenario: A strength modifier applies only while challenging a location
- **WHEN** an effect gives a character +3 strength for this turn with the
  continuous condition "the evaluated object is the challenger in the
  challenge in progress and the defender is a location", and the character
  declares a challenge against a location
- **THEN** the character's strength during that challenge's damage step
  reads the bonus, and the damage dealt includes it

#### Scenario: The bonus does not widen to other defenders or other times
- **WHEN** the same character challenges an exerted character, or acts while
  no challenge is in progress, in the same turn
- **THEN** the strength read carries no bonus, and after the turn ends the
  modifier has expired

#### Scenario: The subject is the modifier carrier, not the effect source
- **WHEN** an effect-created modifier (whose source effect is gone) is
  evaluated while its carrier is the challenger in an in-progress challenge
  against a matching defender
- **THEN** the predicate reads the carrier and holds, without relying on the
  absent source effect

#### Scenario: A read without an evaluated object fails loudly
- **WHEN** the predicate is evaluated in a position whose evaluation scope
  has no target object
- **THEN** evaluation fails with a typed error instead of silently matching
  nothing

#### Scenario: The opposite participant is query-checked
- **WHEN** the declared role's opposite participant does not match the
  predicate's card query (kind, name, state, or characteristic filters,
  play-zone scoped)
- **THEN** the predicate does not hold, and a non-play query zone never
  matches an in-play participant
