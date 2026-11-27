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
