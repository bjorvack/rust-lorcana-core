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
