# Expression semantics

This document defines the AST-level vocabulary used by card definitions. It is the bridge between the [card schema](card-schema.md) and the [runtime model](engine-model.md).

The engine must be able to express the official distinction between **what a card asks for** and **what actually happened**.

## Core expression families

| Family | Purpose |
| --- | --- |
| `SelectionExpr` | Ask a player, engine, or RNG to choose cards, players, names, modes, costs, or orderings |
| `ReferenceExpr` | Refer to source, trigger, bound selections, affected objects, payments, or remaining groups |
| `ValueExpr` | Calculate constants, counts, characteristics, outcomes, and history |
| `ConditionExpr` | Evaluate current state, event history, or bound values |
| `EffectExpr` | Sequence, branch, bind, pay, replace, modify, or perform primitive operations |
| `Duration` | Define when generated effects and modifiers end |
| `TriggerExpr` | Define when abilities trigger and how occurrence limits work |
| `EventQuery` | Query past game events with provenance |

These are not interchangeable. In particular, a cost’s unordered `All` is not an effect’s ordered `Sequence`.

## Selections

A selection is more than a card query. It can select:

- cards in a zone,
- players,
- card names,
- effect modes,
- cost branches,
- stack entries,
- counters,
- orderings,
- random hidden-zone cards.

A card selection should include:

```text
CardSelection
├── query: CardQuery
├── quantity: Quantity
├── chooser: PlayerSelector
├── visibility
└── distinct_by
```

A `CardQuery` should support:

- zone,
- owner,
- card type,
- classifications,
- name matching mode,
- ink set,
- state,
- stack position,
- stat comparison,
- bound-group membership.

### Quantities

Use a shared `Quantity` type:

```text
Exactly(n)
UpTo(n)
AtLeast(n)
Between(min, max)
AnyNumber
AllMatching
```

A `CardQuery` may be written as a named selector (`AnyCharacter`, `YourCharacter`, `OpposingCharacter`, `YourHand`, `YourDeck`, `YourDiscardItems`), which the loader expands to the explicit query. A single-target effect may also take `Select(CardSelection(..))` as its target: the selection is an implicit single-use binding that cannot be referenced again, and multi-step reuse keeps an explicit `bind`.

Important distinctions:

- "Up to 2 chosen characters" selects distinct card instances.
- Two separate instances of "chosen" are independent selections and may allow the same object.
- Damage amounts apply per target: "deal 2 damage to each" and "remove up to 3 damage from each" apply the amount to every referenced object independently, never as one shared budget.
- “Any number of characters with total cost 6 or more” has an aggregate constraint.
- “Exactly 4 items named X” is equality, not “at least four”.
- `AllMatching` is automatic, not a player-facing subset choice: every matching candidate is selected. Ward's choice protection does not filter it because nothing is chosen, although multi-card deck moves still ask only for the required ordering.

### Names

Name selection is not always a card selection. Some effects ask a player to name a card from the card namespace.

Name comparisons need modes:

- `PrintedName`
- `AnyName`

For example, most “a character named Sulley” checks use any-name matching. Some effects compare only the larger printed name and ignore version.

## References

References must be lexical and typed.

Useful references include:

```text
Source
Controller
TriggeringCard
TriggeringPlayer
ThisCard
Binding("chosen")
Binding("singers")
AffectedBy(previous_effect)
RemainderOf("looked_at")
PaidWith(payment)
CardsUnder(stack)
LastKnown(reference)
```

### Why selected is not affected

A selected card may not actually be affected.

For example, a card may say “exert chosen character. If you do, the exerted character cannot ready.” The later reference should be to the successfully exerted character, not merely to whatever the player selected.

Similarly, “the rest” means an earlier group minus objects removed from it.

Therefore effect outcomes must expose both:

- selected objects,
- successfully affected objects.

## Values

A shared `ValueExpr` should be usable for costs, target quantities, damage, healing, draw counts, lore changes, and stat modifiers.

Core value sources:

```text
Fixed(n)
Count(CardQuery)
CountDistinct(projection, group)
Sum(projection, group)
Stat(characteristic, reference)
BoundValue(binding)
ActualOutcome(effect, metric)
EventCount(EventQuery)
EventExists(EventQuery)
Add(a, b)
Subtract(a, b)
Max(a, b)
Min(a, b)
```

### Current, resolved-once, continuous, and historical values

There are at least four timing categories:

| Category | Example | Behavior |
| --- | --- | --- |
| Current state | Strength right now | Evaluated when queried |
| Resolved once | Support amount | Calculated when the ability resolves, then stored |
| Continuous | “+1 Strength for each card in hand” | Recalculated whenever relevant state changes |
| Historical | “If you played a song this turn” | Queried from event history |

A static ability usually remains continuous. A triggered or activated effect usually resolves its value once. The schema should not require authors to choose this manually for every simple effect, but the runtime must make the distinction explicit.

### Negative characteristics

Modifiers should preserve the raw signed value. Effective values may clamp for gameplay purposes.

Example:

```text
Printed Strength:       2
Modifiers:             -5
Raw modified Strength: -3
Effective Strength:     0

Another +2 arrives:
Raw modified Strength: -1
Effective Strength:     0

Another +2 arrives:
Raw modified Strength:  1
Effective Strength:     1
```

Clamping after each modifier would incorrectly erase the prior reduction.

## Conditions

A Boolean algebra is useful for conditions and filters:

```rust
enum ConditionExpr {
    All(Vec<ConditionExpr>),
    Any(Vec<ConditionExpr>),
    Not(Box<ConditionExpr>),
    Predicate(Predicate),
}
```

The same idea supports card queries, static-ability conditions, target restrictions, duration conditions, and deck-building exceptions.

However, not every “and” is a Boolean conjunction. Multiple trigger conditions can mean independent triggers rather than one compound event. See [`Trigger semantics`](#trigger-semantics).

## Effects

The effect AST should include, at minimum:

```text
Sequence
Optional
If
ChooseOne
ChooseModes
PayThen
Bind
ForEachPlayer
ApplyModifier
GrantAbility
CreateTrigger
CreateReplacement
MoveCards
Exert
Ready
DealDamage
PutDamage
RemoveDamage
MoveDamage
GainLore
LoseLore
Draw
Discard
Banish
Reveal
LookAt
Search
Shuffle
```

The exact primitive list will grow. Card-specific variants are not allowed.

### Sequencing

Effects resolve in written order, doing as much as possible. Official rule [CR 6.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-2) treats sentences and clauses as ordered effects.

Sequential effects with costs require `PayThen`, not merely `Sequence`. If the cost cannot be paid, the dependent effect does not happen, while other independent clauses still resolve.

### Generated rule modifiers

`ApplyModifier` handles two different families. Strength, willpower, and
lore use ordinary numeric modifiers. `CanQuest`, `CanChallenge`, and
`CanReady` instead create a typed rule prevention on each object selected
at resolution. The prevention is monotonic — any active instance suffices,
and prevention supersedes permission ([CR 1.2.2](https://lorcana.gg/rules/comprehensive-rules/#r-1-2-2)) —
so it carries no numeric amount or stacking behavior. The only supported
encoding is `Set` with resolved value `0`; a nonzero “permission grant”
fails loudly because ordinary actions are already permitted unless a rule
or effect prevents them.

Quest prevention is checked with the quest limiters at declaration
([CR 4.5.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-5-1-2));
challenge prevention is checked with challenge requirements and limiters
at declaration ([CR 4.6.4.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-4-3));
ready prevention skips the object during the start-of-turn ready step
([CR 3.2.1.1](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-1-1)).
Targets are captured when the effect resolves: a low-cost Scar target
keeps the restriction after a later cost change, while a character entering
play afterwards is not retroactively affected. Duration expiry uses the
same generated-effect clock as other modifiers, including
controller-relative `during their next turn` windows.

### Optional effects

An optional effect must expose its outcome:

```text
Declined
ChosenButNoEffect
Resolved
```

Some later effects depend on whether any optional clause was chosen, even if it had no game effect. A simple boolean is insufficient.

### Modals

Modal effects need explicit mode selection:

```text
ChooseModes {
    modes: [EffectExpr],
    quantity: Quantity,
}
```

This supports “choose one” and “choose both” without forcing optional effects to simulate modes.

## Ability kinds

The four core ability kinds are:

1. Triggered
2. Activated
3. Static
4. Replacement

Official rule [CR 1.6](https://lorcana.gg/rules/comprehensive-rules/#r-1-6) defines these categories.

A triggered ability should be represented as:

```text
TriggeredAbility
├── name: String               (printed ability name; required on authored abilities)
├── trigger: TriggerExpr
├── triggers: [TriggerExpr]    (additional trigger occurrences)
├── condition: ConditionExpr?
├── condition_timing: AtTrigger | AtResolution | Intervening
├── effect: EffectExpr
└── usage_policy: UsagePolicy
```

`guard` and `resolution_condition` are the version-1 form of `condition`; only `lorcana-cli migrate` reads them (see [card-schema.md](card-schema.md#triggered-ability-conditions-and-triggers)).

An activated ability should be represented as:

```text
ActivatedAbility
├── id: AbilityId
├── name: String
├── cost: CostExpr
├── usage_policy: UsagePolicy
└── effect: EffectExpr
```

A static ability should be represented as:

```text
StaticAbility
├── condition: ConditionExpr?
├── duration: Duration
└── modifier: StaticModifier
    ├── Characteristic { target, characteristic, operation, amount }
    ├── GrantKeyword { target, keyword }
    └── Prevent { target, permission }
```

`StaticModifier::Prevent` is continuous prevention: while the ability
applies, matching cards cannot take the denied `Permission` action
(questing, or exerting to sing songs). Prevention supersedes rules and
effects that allow the action (CR 1.2.2) and is checked at the legality
seam — quest limiters at declaration (CR 4.5.1.2), singing candidacy for
the alternate cost (CR 5.4.4.2) — rather than as a numeric value. It is
monotonic: one matching source suffices, so no stacking or duration
comparison applies. Singing is a distinct permission from questing because
the Singer keyword frames exert-to-sing as the character's own capability
(CR 8.11.1). Continuous statics apply immediately, including to cards
entering play later, and end the moment the source leaves the Play zone
(CR 6.4.2.3); query-time evaluation inherits all three properties.

`StaticModifier::PreventChallenge` is the relational form of challenge
prevention. Unlike `Prevent`, it is evaluated against the declared
challenger/defender pair at challenge declaration
([CR 4.6.4.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-4-3)):
the challenger query can read printed cost, while the protected target can
be the source (`can't challenge this character`) or an owner-relative query
(`can't challenge your characters`). The restriction is not precomputed as
a property of either side, so a low-cost challenger may still choose an
unprotected legal target and a higher-cost challenger may choose the
protected one.

`Predicate::SourceState` encodes wordings such as "while this character is
exerted". The source identity comes from the evaluation scope, never from
a name match, so duplicate copies of one card each read their own state.

`StaticModifier::AdditionalInk` increases only the normal ink turn-action allowance. The base allowance is one; duplicate active sources add independently. Uses are counted from command-caused `InkedCard` events in the current turn, so direct effect movement into the inkwell neither consumes nor refreshes the allowance, and replaying the source does not reset uses already taken.

`CardQuery::keyword` filters by keyword possession and shares one meaning
across static targets, selections, and count queries. In play it reads the
effective keyword set — printed keywords, active effect-created grants,
and continuous static grants — because the rules treat a gained keyword as
something the card has (CR 8.1.2, CR 8.2.2); outside play only printed
keywords can match because grants never apply there (CR 6.4.2.3). Keyword
evaluation is depth-capped like characteristic evaluation: acyclic
cross-static chains ("grant Reckless to characters with Evasive" reading
Evasive another static granted) evaluate normally, while a cyclic encoding
fails loudly rather than recursing forever or silently dropping the
filter. Termination for acyclic chains is structural: a static's target is
evaluated only when it grants the queried kind, so unrelated grants never
re-enter the question being answered.

`StaticModifier::GrantKeyword` is the continuous form of a keyword grant:
unlike an effect-created `GrantKeyword` instance it carries no runtime
identity or duration of its own — it exists exactly while its source is in
play and its condition holds, so expiry and leaves-play cleanup never apply
to it. It feeds the same `has_keyword` / valued-keyword query paths as
configured keywords and effect grants, so keyword-driven legality (Evasive,
Ward, Reckless, Rush, Bodyguard) reacts to it without a parallel system.
Non-valued keyword duplicates deduplicate at query time; valued instances
such as Challenger stack across copies (CR 8.1.2).

The modifier target is typed rather than name-shaped:
`StaticTarget::Source` encodes “this character” as the source object
itself, so two copies of the same card in play never buff each other
through it; `StaticTarget::Query` is a zone query re-evaluated
continuously, and combined with `exclude: Source` it encodes “your other
characters”. Printed statics evaluate at query time: each copy applies
exactly once, an opponent's objects are outside a `You` owner scope, and
the modifier ceases the moment its source leaves play because only
in-play sources are scanned.

Because evaluation happens at query time, count-derived amounts (“+1
strength for each card in your hand”) and conditional application
(“while you have a Captain character in play”) recalculate immediately
when the underlying state changes — no event or manual refresh is
involved. Amounts, conditions, and target filters may read other
characteristics; that re-entry is depth-capped, so a cyclic encoding
fails loudly as an evaluation error rather than recursing forever,
while acyclic indirection — counting characters filtered by a
characteristic the static does not modify — evaluates normally.

## Trigger semantics

Do not conflate the following:

| Concept | Meaning |
| --- | --- |
| Condition at trigger time (`AtTrigger`) | Whether the ability is currently allowed to trigger |
| Condition at resolution (`AtResolution`) | Whether its condition is true when it resolves |
| Intervening condition (`Intervening`) | The same condition, checked both when queued and when resolving |
| Usage receipt | Whether this particular ability instance fully resolved already |
| Alternative triggers | Each condition independently creates a trigger |
| Compound trigger | One event predicate must be satisfied |
| Floating trigger | Exists outside the bag until its condition occurs |
| Delayed trigger | Exists outside the bag until its specified moment |

Official rules [CR 6.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-2) cover these distinctions.

“Once per turn” checks successful full resolution, not merely whether the trigger entered the bag. See the Port Authority discussion in the [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).

The implementation evaluates a `condition` when the trigger is queued
(`AtTrigger`, `Intervening`) and when it resolves (`AtResolution`,
`Intervening`) according to its `condition_timing`, and never consumes a
receipt by queueing. Once-per-turn receipts live on game state (keyed per ability
instance or per generated trigger, observable by state checks); once-per-
resolution receipts live in the resolution context. An exhausted receipt
resolves as an explicit, observable no-effect outcome, distinct from not
triggering and from a declined option.

Play-kind triggers — “whenever you play a character”, “whenever you play
an item”, “whenever you play a song” — are typed event predicates:
`TriggerExpr::CardPlayed { kind, player }` matches a `PlayedCard` event
when the playing player satisfies `player` relative to the watching
ability's controller and the played card carries the filtered kind. The
kind reads event provenance rather than the card's current zone, so an
action still matches after it leaves the Play zone for the discard.
Songs are actions, so the `Action` filter includes them while the `Song`
filter narrows to songs only. `filter` may additionally require printed
classifications, a printed-name match, or a printed-cost comparison. Cost
always means the definition's printed cost, never the amount paid after a
payment modifier or free play ([CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4),
[CR 4.3.5-4.3.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-5)).
`ObjectRef::TriggeringCard` lets the resolving effect use the played card
identified by the event rather than the watching card.

Independent trigger clauses are separate trigger occurrences of one
`TriggeredAbility`: `trigger` plus the entries of `triggers`. A John
Silver-style “when you play this character and whenever he quests” ability
therefore is one named ability with a play trigger and a quest trigger, each
an independent trigger opportunity that queues its own instance of the
shared effect; the events are alternatives, never a conjunction ([CR 6.2.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-6)).

Challenge-declaration triggers use the roles fixed during declaration
([CR 4.6.1-4.6.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-1)):
`ChallengeDeclarationParticipation::Challenger` means “when this character
challenges” and `Defender` means “when this character is challenged”.
These triggers queue after declaration and resolve before damage
([CR 4.6.4-4.6.5](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-4)).
The event's controlling player is the challenging player, so choice-driven
effects can use `Chooser::TriggeringPlayer` for “the challenging player
chooses …” independently of the defending object's controller.

Challenge-banish triggers — “whenever this character banishes another
character in a challenge”, “when this character is banished in a
challenge” — are typed event predicates too:
`TriggerExpr::CharacterBanishedInChallenge { participation }` matches a
`CharacterBanishedInChallenge` event, which the game-state check records
when a banished object took damage from a character in a challenge since
the last check ([CR 1.8.1.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-8-1-4)).
The event carries that attribution as provenance: the banished victim as
the event source, plus a challenge mark naming the banisher and the
victim's challenge role, so victim-side triggers still match even though
the victim object leaves play before the trigger scan runs, and even
when the banisher itself is banished in the same simultaneous damage.
The participation selects who the watching ability must be: the
`Banisher`, the `Victim` (optionally narrowed to the challenger or
defender side), or `AnotherControlledVictim` for “another of your
characters” wordings. Banishments with no challenge attribution in the
window — effect damage, direct banishments — record a plain `Banished`
event and never match.

`TriggerExpr::CharacterBanished` is the general counterpart: it matches a
plain `Banished` event or a `CharacterBanishedInChallenge` event unless the
more specific challenge predicate is required. Its `BanishedCardFilter`
can require the victim to be the source (`Source`), another card
(`OtherThanSource`), controlled by a player relative to the watcher
(`owner`), or to satisfy printed classification/name filters. A `keyword`
filter reads the victim's effective keyword set immediately before it
left play, so effect-granted Bodyguard qualifies exactly like printed
Bodyguard; the banishment event stores that snapshot because the object no
longer exists when triggers are scanned. Challenge-only banishment triggers
can use the same victim filter in addition to their participation.

`ObjectRef::TriggeringChallengeBanisher` reads that event provenance when
a triggered ability resolves, targeting the object whose challenge damage
banished the victim. It encodes both “banish the challenging character”
(on a defender victim) and “banish the challenged character” (on a
challenger victim); using it outside challenge-banish trigger resolution
fails loudly rather than targeting an arbitrary object.

A banished card becomes a new card in its destination zone, yet card text
may still refer to “that card” or “this card” ([CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6)).
`EffectExpr::MoveReferencedCards` is the movement operation for those
references. It resolves typed references such as
`ReferenceExpr::TriggeringCard` as card instances without pretending the
former in-play object still exists. `expected_zone` is part of the
reference semantics: for a banished card it is normally `Discard`, so when
two simultaneous triggers can move the same card, resolving one first means
the later reference finds no card in the discard rather than chasing it
into hand or another zone.

`Predicate::ControllerIsActive` encodes “during your turn” in trigger
conditions. It compares the active player with the resolving
ability's controller; negating it covers opponent-turn conditions.

## Durations

Use typed durations:

```text
IndefiniteWhileSourceInPlay
ThisTurn
UntilStartOfNextTurn(player)
DuringNextTurn(player)
DuringNextTurnOfTargetController
While(condition)
UntilConsumed
UntilEvent(event)
```

Duration expiry has official ordering. See [CR 3.4](https://lorcana.gg/rules/comprehensive-rules/#r-3-4) and [CR 6.1.13](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13).

An `UntilEvent` duration watermarks at the generating event when one is recorded, and at creation otherwise — consistently for modifiers and generated effects. Only events strictly after the watermark end the duration, so the generating event itself never ends the effect it created.

A generated effect may outlive the card that generated it. For example, a floating trigger or duration modifier is an `EffectInstance`, not merely a field on the source card. The instance stores its source object provenance, controller, creation event or sequence watermark, duration, and trigger payload independently. Queued work likewise carries its payload and creation context, so source removal neither erases the ability nor reuses a later object identity. Events produced by a generated floating or delayed trigger record the generated `EffectInstanceId` in their provenance.

`DuringNextTurn(player)` remains effect-controller-relative. “During their next turn” on an object-targeted effect is instead `DuringNextTurnOfTargetController`: evaluation derives the referenced player from the affected object's controller. It is inactive during the creation turn, active throughout that controller's next turn, and expires only after that turn ends. Objectless generated effects, replacements, and payment modifiers reject this duration loudly because they have no affected object from which to derive “their”.

A floating trigger is a generated trigger that watches later events for its duration. Each matching occurrence queues an independent bag entry, so repeated Steal from the Rich-style quests do not overwrite one another. Delayed triggers use the same representation for later phase events such as end of turn; both forms resolve even if their source object leaves play first.

## Keywords and granted abilities

Keywords are typed instances, not strings:

```text
Bodyguard
Challenger(n)
Evasive
Reckless
Resist(n)
Rush
Shift(...)
Singer(n)
Support
Ward
```

Set 1 only implements its own keywords, but later keywords should be additive.

Some cards grant complete quoted abilities, not just keywords. That requires an `AbilityExpr` and a stable local ability ID. Payment modifiers, play permissions, and prevention effects are also typed rule modifiers.

Resist +N (Set 2) is a static damage reduction on *dealt* damage: damage that would be dealt to the character is reduced by N per effective instance before damage counters are placed, and a reduction to 0 means the character takes no damage (CR 8.8.1, CR 8.8.2, with CR 1.9.2.1, CR 1.9.4.2, and CR 4.6.6.1 fixing when damage is "dealt" and where modifiers apply). Damage put or moved onto the character is not affected (CR 8.8.3), so only the challenge-damage calculation and the `DealDamage` effect path consult the keyword.

Non-`+N` keywords do not stack. If a duplicate keyword effect applies, the longer-duration instance applies and the other does not. See [CR 8.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-8-1-2).

Implementation decisions that refine the semantics above:

- Runtime keyword grants are `KeywordGrant` records with a typed instance,
  source object, duration, controller, and creation watermark, held on game
  state next to modifiers. Keyword queries (`has_keyword`,
  `challenger_bonus`) derive the effective keyword set from the top card's
  configured keywords plus active grants, so a card leaving play ends its
  grants through the same gained-effects cleanup as modifiers.
- Duplicate non-valued grants deduplicate at grant time: the instance with
  the statically longer duration applies and the other ceases to exist
  (CR 8.1.2). Duration comparison is a documented partial order —
  indefinite outlasts finite, "during next turn" outlasts "until start of
  next turn" and "this turn", "until start of next turn" outlasts "this
  turn" — and equal or incomparable durations keep the incumbent grant.
  Valued keywords such as Challenger keep every instance, each contributing
  its parameter.
- A printed keyword outlasts any finite grant of the same non-valued
  keyword, so queries prefer the configured instance (for example, a
  printed Singer over a granted Singer).
- Ward filters only the target-choice seam of effect resolution: candidates
  controlled by an opponent of the chooser are removed when they carry
  Ward. Effects that do not choose still affect a Ward character
  (CR 8.15.2).
- Support is a triggered ability synthesized when its character quests:
  an optional clause selects another character and applies the questing
  character's current strength as a resolved-once `ThisTurn` modifier.
- Challenge legality consults keywords at the turn-action seam: Evasive
  and the Bodyguard must-challenge limiter validate the declared pair
  (CR 8.6.1, CR 8.3.3), Rush overrides only the drying restriction
  (CR 8.9.1), Challenger adds its bonus in the challenge damage
  calculation only (CR 8.5.1), and Reckless blocks questing and blocks
  declaring the end of the turn while a legal target exists (CR 8.7).
- Resist is summed as a valued keyword like Challenger: the reduction
  reads the character's total effective Resist — intrinsic instances,
  active effect grants, and continuous static grants — on the two
  damage-deal paths only, floored at zero (CR 8.8.1–8.8.3). A deal
  fully reduced to zero is still a deal: the `DamageDealt` event fires
  (so damage-deal triggers occur) while the placed counters are zero,
  per CR 8.8.2's example ("Because Smash is still considered to deal
  damage, Merida's Steady Aim triggered ability occurs"). Dealing a
  base amount of zero is no deal and records nothing.

## Event queries

Historical effects need `EventQuery`, for example:

```text
DidControllerPlayKindThisTurn(Action { song: true })
CountEvents {
    kind: CharacterBanishedInChallenge,
    owner: Opponent,
    this_turn: true,
}
WasPaymentUsed {
    payment: InkDrop,
    purpose: PlayAction,
}
```

An event record must include provenance. See [`engine-model.md`](engine-model.md#event-record).

## Golden expression matrix

Before expanding the runtime, validate the AST against high-risk official interactions. Each golden case should include official text, AST sketch, event trace, expected result, and rules reference. The completed proof lives in [`golden-expression-matrix.md`](golden-expression-matrix.md).

Priority cases include:

| Case | Why it matters |
| --- | --- |
| Support target eligibility | Uses current modified Strength at choice time |
| Rapunzel – Gifted with Healing | Actual damage removed drives draw count |
| Ursula – Power Hungry | Actual lore lost respects zero floor |
| Ariel – Spectacular Singer | “The rest” is an earlier group minus selected cards |
| I2I | Singers selected as payment become references for effects |
| Merlin’s Wand | A cost-produced name becomes a later query |
| Thomas O’Malley – Savvy Vagabond | Highest-cost ties and per-clause player resolution |
| The Black Cauldron + Belle | Card can change zones during its own play process |
| Intense Research | Partial replacement plus payment history |
| Port Authority – Center Hub | “Once” is checked at resolution, not queue time |
| Minnie Mouse – Urban Visionary | Independent optional choices and dependent outcomes |
| Moana – Of Motunui | Printing and wording-version interpretation must be explicit |

If a case requires card-specific Rust logic, the expression model is not ready.

## Proven vocabulary extensions

Writing the golden cases surfaced eight general primitive extensions that the vocabulary needs before implementation: phased per-player resolution, reference-derived name matching, conditional value sources, node-scoped partial replacement, observable usage exhaustion, per-player binding groups, private-zone look events, and announced-card zone re-derivation. Each is specified in [Vocabulary gaps and required primitive extensions](golden-expression-matrix.md#vocabulary-gaps-and-required-primitive-extensions) and carried as a normative requirement of its owning capability spec — `expression-language` for G1, G2, G4, G5, and G8, `effect-resolution` for G1 execution and G3, `runtime-state` for G6, and `turn-actions` for G7.

Implementation decisions that refine the semantics above:

- `PlayCards` plays bound cards through the shared payment algebra with
  typed `EffectPlayCost` modes and typed `EffectPlayRestrictions` (kind,
  classifications, printed-cost bound, source zone) checked at the play
  seam before any candidate moves; see
  [costs and payments](costs-and-payments.md#effect-initiated-plays).
- `CreatePaymentReduction` and static `PaymentReduction` modifiers adjust
  the quoted amount paid only, never the printed cost.
- `MoveCards`, `MoveReferencedCards`, and `Search` carry typed destination
  owners (`EffectController`, `CardOwner`, `IteratedPlayer`) and an
  `enter_exerted` flag: ink entering the inkwell always lands facedown, and
  exerted ink cannot pay until it is legally readied (CR 7.5.6).
- `Shuffle` resolves its deck by player reference or by the owners of a
  bound card group, so "shuffle it into its player's deck" reaches the
  card owner's deck; each shuffle records a `DeckShuffled` event.
- `LookAt` forms a private bound group without changing visibility;
  `Reveal` marks the cards public or privately known and records a
  `CardRevealed` event naming exactly the revealed cards (CR 1.9).
- `EffectStepId` counts clauses in execution order (depth-first, written
  order); a root-level sequence is flattened so written positions match.
- Per-player binding groups collect one part per player whose value is what
  that player's clauses recorded; a player affected by zero contributes
  zero, not an absence. `Sum` and `CountDistinct` aggregate per player: the
  projection over the player's affected cards, or the player's bound scalar
  when they affected none.
- An optional clause's outcome binds as a value: declined is `0`, chosen
  with no effect is `1`, resolved is `2`, so later clauses can read the
  outcome through a value comparison.
- Reference-derived name matching covers `AnyNameOf` (a bound card's
  any-name set), evaluated against the any-name sets of loaded definitions.
