# Engine model

This document defines runtime state, resolution, zones, stacks, events, and official checkpoint ordering. It implements the semantics described in [`expression-semantics.md`](expression-semantics.md).

## Identifiers and object lifetimes

Use distinct identifiers for distinct lifetimes:

| Identifier | Meaning |
| --- | --- |
| `CardDefinitionId` | Configured card mechanics |
| `CardInstanceId` | A physical card in a deck; persists across zones |
| `ObjectInstanceId` | One lifetime in play; reset after leaving play |
| `AbilityInstanceId` | A specific ability on an object or generated effect |
| `EffectInstanceId` | A generated modifier, floating trigger, or delayed trigger |
| `EventId` | One recorded game occurrence |

This distinction is required by official zone-change rules. See [CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6).

A card that leaves play loses gained effects, damage, and other gained characteristics. It may still be referenced as a card, but it becomes a new in-play object if it returns.

Also distinguish:

- `zone == Play`
- `is_in_play`

A facedown card or a card underneath a stack can be in the Play zone without being considered in play.

## Game state

Core state includes:

```text
GameState
├── players
├── turn order
├── active player
├── phase and step
├── turn number
├── zones
├── in-play objects
├── stacks
├── active modifiers
├── generated effects
├── in-progress challenge
├── challenged-this-turn defenders
├── bag
├── resolution continuations
├── event log
├── RNG state
└── counters
```

The engine is headless and deterministic. Player choices are explicit commands. All randomness comes from a seeded RNG.

## Players

The initial constructor supports two players, but core state should store an ordered collection of players and an active-player cursor. Do not hard-code “the opponent is always the other player.”

Player selectors should support:

- you/controller,
- source controller,
- active player,
- all opponents,
- chosen player,
- all players,
- teammates, when multiplayer is implemented later.

## Zones

Zones are distinct:

- Deck
- Hand
- Play
- Inkwell
- Discard
- Bag

Official rules [CR 7.1](https://lorcana.gg/rules/comprehensive-rules/#r-7-1) define public and private zones. Deck, hand, and inkwell are private; play, discard, and bag are public.

Visibility is separate from zone:

```text
FaceUp
FaceDown
Revealed
PrivatelyKnown
```

No player can look at a card in an inkwell, even its owner. See [CR 7.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-4).

A card in the Play zone is not necessarily in play if it is facedown or underneath another card. A facedown object is not in play at all, so neither its top nor its underneath cards answer a play-zone query.

## Stacks

A Shift stack is a runtime object:

```text
CardStack
├── ordered entries
│   ├── card instance
│   ├── visibility
│   └── original definition
├── top card
├── ready/exerted state
├── drying state
├── damage
└── active modifiers
```

Rules from [CR 5.1.1.5](https://lorcana.gg/rules/comprehensive-rules/#r-5-1-1-5) through [CR 5.1.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-5-1-1-8) and [CR 8.10](https://lorcana.gg/rules/comprehensive-rules/#r-8-10) require:

- only the top card supplies current characteristics;
- cards underneath do not contribute rules text;
- the stack keeps damage, ready/exerted state, drying state, and available actions;
- shifting onto an exerted card makes the shifted card exerted;
- shifting onto a drying card makes the shifted card drying;
- moving the top card out of play normally moves the whole stack;
- cards in the stack dissolve and gain the top card’s new-zone state.

Stack movement should be represented as an atomic `ZoneTransitionBatch`:

```text
ZoneTransitionBatch
├── cards
├── previous stack positions
├── previous states
├── origin zone
├── destination zone
├── destination visibility/state
└── source event
```

Card text can later extract one card from a stack instead of moving the whole stack, but that must be an explicit operation. Never partially move a stack by default.

## Modifiers

Characteristics are calculated from printed values plus active modifiers. The engine must not overwrite a card’s printed value.

A modifier should include:

```text
Modifier
├── target
├── characteristic
├── amount
├── operation
├── source
├── duration
├── application mode
└── generation event
```

Amount timing is critical:

| Amount | Meaning |
| --- | --- |
| Resolved | Calculated once when an effect resolves |
| Continuous | Recalculated while the modifier applies |
| Historical | Queried from event history |

Support stores a resolved amount. “+1 Strength for each card in your hand” remains continuous.

Modifier application also needs modes:

```text
AppliedAtResolution
Continuous
```

An applied static effect affects cards present when it resolves. A continuous static effect can also affect cards entering play later. See [CR 6.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-4-2).

Every generated modifier records the **controller of the effect that created it** at creation (`add_modifier`/`add_rule_modifier` take it explicitly; the machine threads `context.controller`). Player-relative durations — `UntilStartOfNextTurn`, `DuringNextTurn` — resolve their player reference against that recorded controller, so an effect that resolves during the opponent's turn still anchors "the start of your next turn" to its own controller's turn (CR 3.2.1.3, CR 6.1.13). There is no active-player fallback: falling back would silently re-anchor durations created mid-opponent-turn.

Rule modifiers prevent actions; **permission modifiers** are their grant-side
counterpart and live in their own registry (`ModifierRegistry.permission_grants`).
A permission modifier records the target object, the typed
`PermissionGrant` (e.g. `ChallengeReadyCharacters`), and the same duration
fields as a rule modifier, with identical duration semantics. Grant checks
(`permission_grant_active`) never consult the prevention checks: prevention
supersedes everything (CR 1.2.2), and a grant only relaxes one typed
illegality while it is active. The challenge legality seam consults the
challenger's grants when the defender is ready; the Bodyguard limiter uses
the same answer to decide which Bodyguards count as challengeable.

Generated effects that carry a **delayed trigger** may also carry a
**binding snapshot** (`GeneratedEffect.bindings`): the bindings a
`CreateTrigger` clause names at creation, copied into the queued trigger's
`EffectContext` and seeded into the resolving context when the bag resolves
that trigger. The snapshot survives past the creating resolution — across
turns if the trigger is delayed to end of turn — because it lives on game
state, not on the long-gone resolver.

## Events

Every game occurrence should become an event record:

```text
EventRecord
├── EventId
├── kind
├── source
├── cause
├── controller
├── affected cards and players
├── origin and destination
├── challenge or action reference
├── ability or effect reference
├── payment reference
├── turn and sequence number
└── previous characteristics where needed
```

Event provenance is required for:

- banished in a challenge,
- banished by an ability,
- discarded versus moved to discard,
- damage dealt versus damage taken,
- ink paid versus counters removed for another purpose,
- cards played from hand, discard, or another zone, including which named
  play option the play used (CR 4.3.2.2),
- simultaneous leave-play events,
- deck shuffles (the deck's owner) and explicit card reveals (the revealed
  cards; private looks record no reveal event),
- departures from play by single-card effect moves and command moves: the
  event names the **departed object** as its source and carries origin and
  destination zones, so a leaving card's own "when he leaves play" ability
  is findable by the provenance scan after the object is gone.

Historical queries use these records. See [`expression-semantics.md`](expression-semantics.md#event-queries).

## Player-facing views

Views redact hidden information; the redaction rules are the public read
side of the zones model. The wasm facade (`crates/lorcana-wasm`) serves them
as JSON.

`view_for(player)` produces a [`GameView`](crates/lorcana-core/src/state/events.rs):
ordered players, turn state, public lore totals, card-instance views, object
views, and the active modifiers whose target is visible. The view-side rules
and their official bases:

- **Event tail.** `Session::events_since(cursor)` returns every event
  committed after a cursor in commit order with the provenance the log
  records (kind, cause, affected cards and players, origin/destination,
  payment reference). The cursor is the last delivered event's identifier;
  event identifiers are monotonic and the log is append-only, so a cursor
  beyond the log is a broken client and fails loudly. The cursor is
  intentionally not the per-turn event sequence, which resets each turn
  (CR 1.8 provenance; the tail is a UI read, not a rules concept).
- **Pending view.** `Session::pending_view()` returns the ordered public bag
  — each player's pending triggered effects in bag order, players in turn
  order from the active player, with source references — and the pending
  decision (kind, chooser, source object) or `null` when the machine awaits
  a command rather than an answer. The bag is public
  ([CR 7.1.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-2-1)); a
  queued trigger's source reference stays visible even after its source
  object left play.
- **Effective characteristics.** Each visible object view carries the
  effective strength, willpower, and lore (printed value plus active
  modifiers and continuous statics), the effective cost (printed cost plus
  applicable payment modifiers and static adjustments, floored at zero,
  CR 1.5.4), and the active keyword families split into printed (the
  definition's) and granted (effect grants and continuous statics). Faces
  the viewer cannot see report zeros and empty keyword sets, and modifier
  amounts are visible only when the target's top face is visible — a
  continuous amount is evaluated at view time, not leaked from a hidden
  source.
- **Inkwell tiers.** Inkwell identities follow the knowledge tiers
  (CR 4.2.1.1 / 4.2.3.2 / 7.5.6): turn-action inked cards are public,
  effect-inked cards from a hand stay owner-known, and effect-inked cards
  from other zones are known only to viewers who saw them in the source
  zone — read from the ink event's provenance. Exertion is public status
  (CR 7.5.4): every inkwell card view carries `exerted`. No query path
  performs a free look at inkwell faces. See
  [`rules-map.md`](rules-map.md#inkwell-knowledge-tiers).
- **Deck redaction.** Deck faces are count-only knowledge even to the owner
  (CR 7.2.2); the view redacts them unless a look effect set the instance's
  visibility (`PrivatelyKnown`/`Revealed`), and a later move withdraws the
  knowledge again.

## Game-state checks

Game-state checks are checkpointed fixpoints, not immediate reactions.

At each official checkpoint:

1. Find all conditions.
2. Apply all results found in that check.
3. Queue resulting triggered abilities without resolving them.
4. Repeat until no new conditions are found.
5. Resolve pending bag abilities if the checkpoint requires it.

Official checkpoints are defined by [CR 1.8.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-8-1).

This prevents transient lethal damage from incorrectly banishing a character and preserves causation when several cards leave play simultaneously.

The implementation scans only events committed since the last check (a
scan watermark on the resolver), evaluates trigger conditions with `AtTrigger` or `Intervening` timing at queue time,
and applies all lethal-damage results found in a pass together before
repeating. Play events carry the created in-play object as event-time
provenance, so trigger matching does not depend on where the card is when
the check runs. Ink and play-payment events are trigger sources too: an
`InkedCard` event names the inkwell that accepted the card, and a
`PaymentApplied` event carries payment provenance whose id resolves to the
completed payment record — the seam that identifies the played card, since
the event's affected cards are the payment resources rather than the card
played. State-based conditions cover lethal damage (damage at or
above effective willpower banishes, CR 1.8.1.4), the 20-lore victory
(read from current totals when the check occurs, CR 1.8.1.1 with
CR 1.8.5, several eligible players resolving in turn order per
CR 1.8.4), and the turn-end deck-out loss (CR 1.8.1.2). The first result
that occurs ends the game: `GameState::result` records the winner and
reason, the machine returns `TurnOutcome::GameEnded`, and every later
command is rejected with `RejectionKind::GameEnded` (CR 2.3.3).

## Resolution machine

The engine uses explicit continuations rather than unrestricted recursion:

```text
ResolutionStep
├── effect continuation
├── nested action continuation
├── payment continuation
├── choice continuation
├── bag barrier
├── game-state checkpoint
└── duration checkpoint
```

Triggers wait until the enclosing turn action or effect is complete. A nested action’s effect resolves after its parent effect but before older bag triggers. See [CR 6.7.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-8).

The implementation is a suspension-based queue in `resolution/`:

- Effect work advances one clause at a time over a heap frame stack
  (`EffectCursor`), so nested sequences push frames instead of call depth.
  A root-level sequence is flattened so `EffectStepId` positions match
  written clause positions.
- A `PayThen` yields a payment step; the payment runs through the payment
  planner, binds its used resources, and an unpayable cost records a typed
  `UnpayableCost` failure that skips only the dependent clause.
- Choice clauses (optional, modes, card selections, bag abilities, cost
  branches, orderings) park the pending step at the front of the queue and
  return to the caller; submitting a typed answer continues exactly where
  the resolution stopped. Illegal answers are rejected without touching
  state.
- Every clause executes through the replacement pipeline before it occurs,
  so rewrites are pre-event rewrites of the proposed node, never post-event
  undos.
- Root-effect completion schedules, in order: a game-state check, any
  nested actions waited for, and the bag barrier.
- A `PlayCards` clause plays validated candidates through the shared
  payment algebra and the normal entered-play event shape; a nested action
  also schedules its effect plus a follow-up discard move. Every candidate
  is checked against the play's typed restrictions — kind, required
  classifications, printed-cost bound, bound printed-cost ceiling, source
  zone — before any candidate
  pays or moves, so a refused candidate never leaves a partial play behind.
- A `MoveToLocation` clause routes effect-initiated movement through the
  move flow (CR 4.7): the destination must resolve to one in-play location,
  a non-free move plans and pays that location's move cost through the
  payment planner per character, a free move charges nothing, and every
  arrival records a `CharacterMovedToLocation` event either way, so arrival
  triggers resolve identically for both. An unpayable move cost records an
  `UnpayableCost` failure and leaves that character where it was; a
  destination that is not an in-play location and a moved object that is not
  a character fail loudly.
- The event scan reads triggered abilities from two sources: the watcher's
  card definition, and the granted complete abilities its ability
  instances carry. A granted instance stores its full payload, resolved
  from the granting card's definition at grant time (an undefined grant is
  a loud error, never a dead instance), and the bearer object is the
  granted trigger's source. Grants expire with their duration anchor:
  boundary sweeps remove both the anchor effect and the instances it
  carries, while the banished-watcher snapshot still reads a bearer's
  granted trigger from the banishment batch (CR 1.8.2) so "when this
  character is banished in a challenge" fires even though the grant is
  anchored to the bearer that just left play. A granted copy of an
  ability the bearer already has printed never fires twice — printed IDs
  shadow granted ones.
- Resolution is bounded: a step limit and a frame-depth limit turn loops
  and runaway nesting into typed errors, so every resolution terminates
  deterministically.

## Bag

The bag is not a conventional stack.

Official rules [CR 7.7](https://lorcana.gg/rules/comprehensive-rules/#r-7-7) define this process:

1. Check which players have abilities in the bag.
2. The active player chooses one of their own abilities and fully resolves it.
3. After each resolution and game-state check, the same player continues while they still have abilities.
4. When they have none, the bag passes in turn order.
5. New triggers may join later bag checks.
6. Continue until the bag is empty.

The bag should be per-player and unordered from the engine’s perspective. The current resolver chooses which of their own abilities to resolve.

The implementation stores the bag as a per-player list in zone state whose
order the resolver treats as insignificant when selecting. At a barrier the
next player in turn order, starting from the active player, chooses one of
their own abilities through a validated bag-ability choice; the ability
resolves fully, a game-state check runs, and the same player continues
while they still have abilities before the bag passes in turn order.
Triggers queued while the bag drains join later passes. Each ability’s
usage receipt is checked and consumed at its resolution, and a spent
receipt resolves as an explicit `UsageExhausted` outcome rather than not
triggering.

## Turn and checkpoint model

A turn has three phases:

```text
Start-of-Turn
    Ready
    Set
    Draw
Main
End-of-Turn
```

Official rules are in [CR 3](https://lorcana.gg/rules/comprehensive-rules/#r-3-1).

The turn machine drives the phases. During the Ready step the active
player's cards and inkwell ready — the step records an `ObjectReadied`
event only for objects that actually transition from exerted to ready
(CR 3.2.1.1), the same rule the `Ready` effect follows — and "at the
start of your turn" triggers, ready triggers included, queue through a
game-state check but do not resolve until the Set step's bag drain
(CR 3.2.1.4, CR 3.2.2.3). The Set
step ends drying for the active player's characters and gains the active
player each in-play location's effective Lore value (CR 3.2.2.2), after which the bag
drains (CR 3.2.2.3). The Draw step draws one card — skipped on the first
turn of the game (CR 3.2.3.1) — and the Main Phase opens once the bag is
empty. A game-state check ends each step (CR 1.8.1).

The end-of-turn order is important:

1. End-of-turn triggered abilities resolve.
2. Effects that end at end of turn expire.
3. Triggers caused by expiration resolve.
4. A final game-state check occurs.

See [CR 3.4](https://lorcana.gg/rules/comprehensive-rules/#r-3-4).

The state substrate maps this onto the turn boundary: `ThisTurn` modifiers
stay active through the whole end-of-turn phase so triggers can still read
them. The turn machine owns the phase's internal order: end-of-turn
triggers resolve from the bag first, then the machine ends `ThisTurn`
effects (CR 3.4.1.2) and resolves any triggers the expiry caused, and the
final game-state check runs before the turn advances. The state layer's
boundary sweep remains as a backstop for effects created during the phase.

The turn advance also clears the per-turn challenge record: the set of
objects that were challenged this turn as the defender of a declared
challenge (CR 4.6.4), which `StateFilter::ChallengedThisTurn` reads for
"was challenged this turn" wordings. Only defenders are recorded — the
printed wordings so far ask who **was challenged**, not who challenged.

Duration evaluation is a distinct predicate from current application: a
`DuringNextTurn` modifier applies nothing between its creation and its
target turn without having ended, so expiry checks the duration's end
rather than the current contribution. `DuringNextTurn(player)` is relative
to the effect controller's chosen player reference. Object-targeted “during
their next turn” effects use `DuringNextTurnOfTargetController`; the target
object's controller determines the turn, even when the effect controller is
that player's opponent. At the state layer's phase
granularity, an `UntilStartOfNextTurn` effect stays active through the
whole Start-of-Turn Phase of the target turn — the Comprehensive Rules end
it inside that phase ([CR 3.2.1.3](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-1-3)),
and step-level granularity arrives with the turn machine. Zone order
convention: the end of a zone's list is the top of the deck.

## Turn actions

Core turn actions are explicit processes, implemented by the turn machine
(`crates/lorcana-core/src/turn/`):

| Action | Required process |
| --- | --- |
| Ink a card | Verify inkable, once-per-turn limit, move face down to inkwell |
| Play a card | Announce, check play prevention, choose cost option, calculate total, pay, enter play or resolve action |
| Use activated ability | Announce, choose cost option, calculate total, pay (named payments bind their paid cards), resolve effect |
| Quest | Declare, check limits and costs, exert, gain lore, resolve triggers |
| Challenge | Declaration step, bag, damage step, game-state check, bag, end challenge |
| Move a character | Declare, choose location, calculate and pay cost, move |

Effect-initiated movement (`MoveToLocation`, [expression semantics](expression-semantics.md#moving-to-a-location)) resolves through the same move flow — cost payment unless free, arrival event, arrival triggers — without being a turn action.

Official rules are in [CR 4](https://lorcana.gg/rules/comprehensive-rules/#r-4-1).

Actions remain in the Play zone while their effects resolve. They do not
yet count themselves in the discard for effects checking the discard during
their own resolution.

The machine validates the complete action on a cloned candidate before any
commit: a rejected action leaves game state, event history, payment
resources, and pending triggers unchanged (CR 1.7.6, CR 4.1.4). After a
commit, a checkpoint resolver runs the game-state check and the bag
barrier at the official points, so a turn action's triggers resolve through
the bag before the next command is accepted (CR 4.1.2). Each resolver's
trigger scan starts at the event-log watermark captured before the action
committed, so only the action's own events are scanned, exactly once.

Play options delegate to the payment planner (normal, Shift, singing, and
free play; CR 4.3.2.2). Continuous play prevention (`PreventPlay` statics)
is a play limiter checked at declaration on both play paths — hand plays
reject with `play-prevented`, effect-initiated plays fail as a
play-restriction violation — before anything is planned or paid
(CR 1.2.2). The announced card's zone is re-derived from its
instance after payment, so a card that changed zones during its own play
process is played from its new zone (CR 4.3.2). Enter-play application is
part of the play step: a played character enters play drying (CR 5.1.1.11),
a Shift play inherits the covered stack's exerted, drying, and damage state
as it enters (CR 8.10), and the played event — which on-play triggers match
— is recorded only after the card is fully in play, so no observer can act
on an unmodified intermediate state (CR 4.3.3, CR 6.7.9). An action card
resolves its effects while in the Play zone and moves to the discard after
the effect resolves and before the bag drains (CR 4.3.3.2, CR 6.7.1.2).

Questing is a declare → limit checks → exert → gain lore → bag process; the
quest records a `CharacterQuested` event after the lore event, so lore is
gained before quest triggers resolve (CR 4.5.2). A character with Support
queues a synthesized floating trigger carrying the quest event, which
resolves through the bag (CR 8.13.1). A challenge commits its
declaration (exertion plus a `ChallengeDeclared` event), validates the
keyword limiters — Evasive (CR 8.6.1) and the Bodyguard must-challenge
limiter (CR 8.3.3) against the declared pair, Rush overriding only the
drying restriction (CR 8.9.1) — resolves declaration triggers through a bag
barrier, then calculates damage — negative strength counts as zero, the
challenger's Challenger bonus applies only here (CR 8.5.1), and the
victim's Resist reduces the amount dealt to it before it is placed
(CR 8.8.1) — applies both participants' damage simultaneously, and runs the game-state check and bag
barrier before the challenge ends (CR 4.6). A participant removed before
the damage step ends the challenge without damage; readying a challenger
does not remove it (CR 4.6.4.4, CR 4.6.9). Reckless blocks questing
(CR 8.7.2) and blocks declaring the end of the turn while a ready Reckless
character has a legal opposing character to challenge (CR 8.7.3). Effect
target choices exclude opponent-controlled characters with Ward
(CR 8.15.1).

Locations are implemented as their own card kind (CR 4.3.3.1, CR 4.6.8,
CR 4.7): a location enters the Play zone and never dries, the Set step
gains the controller lore per location (CR 3.2.2.2), and a challenge
places damage on the location instead of trading strength (locations have
no Strength and deal no damage back, CR 4.6.8.3). A character moved to a
location records the relation on the character object
(`Object.at_location`); every object-removal path clears it, so a banished
location leaves its characters in play but unlocated (CR 5.6.6). The move
turn action quotes the location's move cost through the payment planner
and only accepts the active player's own locations (CR 4.7.1); alternate
or free move costs are not implemented and fail loudly. The Bodyguard
limiter names characters only (CR 8.3.3), so it is skipped when the
defender is a location.

Trigger scoping is deliberate design or a deliberate milestone, never a
silent gap:

- `TriggerExpr::StartOfTurn` and `TriggerExpr::EndOfTurn` match the
  phase-start events for every player's abilities, and that is the
  intended vocabulary: the printed "at the start of your turn" / "each
  opponent's turn" scoping composes on the documented
  `Predicate::ControllerIsActive` convention (bare trigger plus
  `ControllerIsActive` for your turn, `Not(ControllerIsActive)` for an
  opponent's turn) rather than a controller filter on the trigger
  itself. The change `add-turn-boundary-triggers`' Step 0 probe measured
  every turn-boundary wording in the corpus and confirmed the existing
  surface expresses all of them; the pin tests live in
  `crates/lorcana-core/tests/turn_actions/turn_boundary.rs`. A
  turn-boundary trigger with no scoping condition deliberately queues
  for any controller ("at the start of a turn").
- Expiry-trigger queueing is structurally present (the End-of-Turn phase
  runs a checkpoint after `ThisTurn` effects end) but vacuous: expiry
  records no event and no trigger variant matches it yet, so step 3 of
  the CR 3.4 order queues nothing until that vocabulary lands.

## Quest state machine

```text
Quest:
Declare
→ Check limits and costs
→ Exert
→ Gain lore
→ Bag
→ Complete
```

Official rules are in [CR 4.5](https://lorcana.gg/rules/comprehensive-rules/#r-4-5).

Lore is gained before quest triggers resolve.

## Challenge state machine

```text
Challenge:
Declaration
→ Check limits and costs
→ Exert challenger
→ Bag
→ Damage calculation
→ Simultaneous damage
→ Game-state check
→ Bag
→ End challenge
→ After-challenge effects
```

Official rules are in [CR 4.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-6).

Important consequences:

- Triggers from declaration resolve before damage.
- A participant removed before damage prevents that damage.
- Readying a challenger does not remove it from the challenge.
- Damage is simultaneous.
- “While challenging” effects end after the challenge completes.

The challenge window is recorded state, not just a machine stage:
`GameState.challenge` names the challenger and defender from declaration
to the challenge end step, then clears. Static conditions cannot read
machine stages, so `Predicate::InChallenge(ChallengeRole)` evaluates
against this record — `Defender` for "while this character is being
challenged", `Challenger` for "while challenging".
`Predicate::InChallengeWith { role, other }` extends the same record with
a kind constraint on the opposite participant and takes the *evaluated
object* as its subject instead of the expression source: a
challenge-damage or legality read evaluates it with the modifier carrier
or static candidate in the target slot, so an effect-created modifier —
whose source effect is gone by the time the condition is re-read — still
resolves per modified object. The damage step reads the challenger's
strength through the ordinary characteristic calculation while the
window is open, which is how a continuous conditional amount ("+3 {S}
while challenging a location", CR 4.6.8) lands in challenge damage
without its own machinery.

## Enter-play pipeline

“Enters play” modifiers are static effects applied as the card is being played but before it is put into play. They are not ordinary on-play triggers or generic replacement effects.

Official rules are in [CR 4.3.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-3) and [CR 6.7.9](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-9).

The pipeline applies:

1. Effects from the card entering play.
2. Effects from other sources.

There is no unmodified intermediate in-play state.

A character's printed `EntersPlayExerted` static marker is an enter-play
state of this kind, not a trigger: both play paths — the turn machine's
hand and Shift plays and the resolver's effect-initiated plays — apply it
after Shift inheritance and before the played-card event makes the entry
observable, exactly where Bodyguard's optional exerted entry is applied
(CR 8.3.2). The entry records no exert event; drying and the ready step
keep their ordinary behavior, so the character readies on its controller's
next ready step.

## Choice handling

Every player-facing choice becomes a typed decision:

```text
SelectCards
SelectPlayers
SelectName
SelectEffectMode
SelectCostBranch
SelectBagAbility
OrderCards
ChooseMulligan
```

The engine validates legality and returns only legal options where applicable. If no legal choice exists, the effect resolves according to official rules and the choice is not treated as an illegal action.

For example, an “up to” selection may choose zero. A mandatory choice with no legal candidates may cause that portion of the effect to resolve with no effect while other clauses continue.

## Replacements

Replacement effects rewrite proposed events before they occur. They must not be implemented as post-event undo.

Official rules are in [CR 6.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-5).

Required behavior:

- Self-replacement applies first.
- The affected player chooses among applicable replacements.
- A replacement applies once per event.
- Duplicate instances of the same replacement cannot stack.
- The modified event can trigger other abilities.
- Partial replacement can rewrite one node without discarding the rest of the effect.

See [Intense Research](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) for a partial replacement example.

The implementation stores replacements typed on game state and runs every
clause through the replacement pipeline before it executes, so rewrites are
pre-event rewrites of the proposed node. With the current node scoping an
instance rewrites exactly one node — the rewriting clause executes in place
of the proposed one and sibling clauses continue as originally defined —
and event-shape predicates that let one instance rewrite every matching
event extend with richer event descriptions.

Applicability evaluates with the proposed event's facts in scope: before a
clause executes, the pipeline derives damage-shaped facts from it (kind,
victim objects, amount) and attaches them to the evaluation scope, so
`Predicate::ProposedEvent { kind, victim }` matches the node and the
rewrite reads "that much" through `ValueExpr::ProposedEventAmount`. The
facts travel on the rewrite frame's effect context; clauses with no damage
shape propose nothing, which is not an error.

Challenge damage reaches the same pipeline even though the challenge
process deals it outside the resolver. The Challenge step proposes each
side's damage event to the typed replacements first (amount = the dealt
amount before Resist, so a rewrite still sees "that many" when Resist
reduces the actual placement); a single applicable replacement schedules
its rewrite directly, while several applicants park the step on the
affected player's choice (described below); once chosen, the pass moves
to a `DamageRewrites` step that drains one rewrite per pass as ordinary
machine effect work, with a context carrying the replacement's source,
its controller, and the proposed event facts. The rewrite's resolution can
queue triggers like any other clause; remaining damage passes continue
afterward. If no replacement applies, the damage is placed directly.

Challenge-damage proposals carry the challenge's participants
(`ProposedEventFacts.challenge`: challenger and defender object
instances), evaluated against the pre-damage state so neither side's
placed damage changes the other side's applicability mid-application
(CR 4.6.6.2's simultaneity). Effect-initiated damage proposals carry no
challenge context, so a challenge-gated condition rewrites only the
challenge's own damage, never effect damage dealt during the challenge.

Applicability scopes per replacement: each candidate is evaluated with its
own source and controller, so "yours" in a victim filter resolves against
the replacement's controller, not the proposing effect's.

Implemented: the affected player chooses among applicable replacements.
When more than one applicant applies to a proposed event — at the
resolver seam and at the challenge-damage seam alike — the machine
presents them in a stable order (the victim's own replacement first,
then identifier order) and suspends on a typed choice
(`ChoiceRequest::Replacement`) for the affected player
([CR 6.5.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-3));
there is no default first pick, and an unscripted or illegal answer
fails loudly at the ordinary choice seam. The chosen rewrite applies
([CR 6.5.7.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-7-2));
the remaining applicants re-evaluate against the event as it now exists
and silently drop out when their expectation no longer matches
([CR 6.5.7.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-7-3)).
Several instances of one effect offer an instance choice, and the
unchosen instances cease to exist — removed without applying, consuming
receipts, or recording history
([CR 6.5.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-8));
the SN10 ruling for Rapunzel – Ready for Adventure is the canonical
case — two instances on one event, the player chooses, the other
ceases (see the
[set release notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/)).
A single applicant applies silently, including a lone self-replacement,
which applies before any choice is offered
([CR 6.5.7.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-7-1)),
so committed single-applicant scenarios gain no choice step.

## Multiplayer

The initial runtime supports two players, but the model should not prevent multiplayer:

- turn order is a list;
- bag passing follows player order;
- effects affecting multiple players resolve per clause in active-player order;
- optional decisions are made independently per player;
- effects generated before a player leaves can outlast that player.

Official multiplayer rules are in [CR 9](https://lorcana.gg/rules/comprehensive-rules/#r-9-1).

## Determinism and replay

The engine should expose:

- a seeded RNG interface,
- a full event log,
- replayable choices,
- deterministic game-state snapshots,
- clear public/private views for future UIs.

Tests should be able to replay a seed and assert both final state and event trace.

## Module layout

Source modules follow the concepts in this document. The file-size budget and
split rules are in [rust-guidelines](rust-guidelines.md); the map below is the
authoritative concept-to-module assignment:

```text
state/
  eval/        characteristics, query evaluation, modifier/keyword liveness
  planner/     cost planning (plan), commit/execution (commit),
               normal plays (play), singing (sing), shift (shift)
  game/        core types and construction (mod), zones and movement (zones),
               instances/objects/abilities (objects), generated effects and
               replacements and modifiers (effects), events and ids (events),
               lore and ink counters (resources), payment modifiers (payment),
               turn and phase and usage (turn)
resolution/
  machine/     run loop and per-player iteration (mod), choices (choices),
               effect primitives (effects), reference and value evaluation
               (references), triggers and bag (triggers), replacements and
               durations and game-state checks (replacements),
               trigger and predicate matching (matching)
turn/
  machine/     turn machine core and submit API (mod), turn-structure steps
               (steps), turn actions (actions)
```

Each directory module re-exports its submodules' public items from its
`mod.rs`, so external paths (for example `lorcana_core::state::game::GameState`)
stay stable across the split.
