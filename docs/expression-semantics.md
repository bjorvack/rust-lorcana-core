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
- printed-cost comparison against a fixed threshold (`cost`) or against a
  referenced object's current characteristic (`dynamic_cost`),
- bound-group membership,
- the character-to-location relation (`at_location`: any in-play location,
  no location, the source location, or a bound location).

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
PaidWith("discarded")
CardsUnder(stack)
LastKnown(reference)
```

`PaidWith` names a **payment** a cost declared: a `DiscardBound` or
`BanishBound` cost leaf records the cards it paid under its binding, the
activation or `PayThen` seam seeds them into the effect context, and the
reference resolves to them. The paid card has
usually left play, so a `Stat` read on a payment reference answers from the
card's printed definition and requires the binding to hold exactly one card
(see [costs and payments](costs-and-payments.md#named-payments)). A payment
that also recorded the cards' **last-known characteristics** — what they were
just before the payment moved them out of play, modifiers included
([CR 6.7.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-7)) — answers
from that record instead; a bound banish is the recording case, because a
comparison against a banished character's strength must honor the boost the
character had in play.

A `Stat` read on an ordinary `Binding` reference is the live counterpart: the
bound object is still in play, so the read answers its **current**
characteristic, modifiers included
([CR 4.6.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-2) resolution-time
characteristic reads). The reference resolves like the dynamic cost filter's:
exactly one live in-play object, so an empty or unpopulated binding, a
multi-card group, or a dissolved object has no live answer and fails loudly
with a typed error instead of answering 0 or skipping the effect.

### Why selected is not affected

A selected card may not actually be affected.

For example, a card may say “exert chosen character. If you do, the exerted character cannot ready.” The later reference should be to the successfully exerted character, not merely to whatever the player selected.

Similarly, “the rest” means an earlier group minus objects removed from it.

Therefore effect outcomes must expose both:

- selected objects,
- successfully affected objects.

### References to a dissolved source

Card queries can name `Source` (for example `exclude: Source`) while the
source object no longer exists — a post-banishment trigger is the common
case. When the referenced object has dissolved, the reference resolves to
an empty card set, so an exclusion is vacuously satisfied and a positive
filter matches nothing. The evaluation degrades to no-match rather than
erroring because the printed ability still resolves; it just cannot see
its former source. Scalar reads that have no sensible empty answer
(`Stat`, `DamageOn`) keep failing loudly instead.

### Dynamic cost filters

`CardQuery::dynamic_cost` compares a candidate's **printed cost** against
a referenced object's **current characteristic** — "return chosen item
with cost equal to or less than this character's {S}":

```text
DynamicCostFilter {
    op: ComparisonOp,
    of: ReferenceExpr,          // Source, ThisCard, or a bound card group
    characteristic: Characteristic,
}
```

The candidate side stays the definition's printed cost, independent of
payment modifiers ([CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4),
[CR 4.3.5](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-5)), exactly
like the fixed-threshold `cost` sibling; only the bound is live. The bound
is read at selection time ([CR 4.6.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-2)
resolution-time characteristic reads), so a strength modification on the
referenced object this turn widens or narrows the selection immediately —
unlike the fixed threshold, which bakes one number into card data. The
reference resolves like every other scalar characteristic read: it must
name exactly one in-play object, and a dissolved source, an unpopulated
binding, or a multi-card group fails the selection with a typed error
rather than silently matching every candidate or none. It is the sibling
form of the fixed filter, not a replacement: committed card data keeps the
fixed shape byte-for-byte, and the two filters never appear in one query.

## Values

A shared `ValueExpr` should be usable for costs, target quantities, damage, healing, draw counts, lore changes, and stat modifiers.

Core value sources:

```text
Fixed(n)
Count(CardQuery)
CountDistinct(projection, group)
Sum(projection, group)
Stat(characteristic, reference)
DamageOn(reference)
PlayerLore(player)
BoundValue(binding)
ActualOutcome(effect, metric)
EventCount(EventQuery)
EventExists(EventQuery)
ProposedEventAmount
Add(a, b)
Subtract(a, b)
Max(a, b)
Min(a, b)
```

`PlayerLore(player)` reads a player's current lore total. Only
single-player scopes are legal: `You` (the evaluating controller) and, inside
per-player iteration, `Iterated` — the encoding of "each opponent with more
lore than you" is a `ValueComparison` of `PlayerLore(Iterated)` against
`PlayerLore(You)` inside `ForEachPlayer`. Conditions and values inside
per-player iteration resolve `Iterated` to the player whose clauses are
running. A multi-player scope (`Opponent`, `Any`) or a binding-derived owner
has no single answer: validation rejects it, and evaluation fails loudly.

`ProposedEventAmount` reads the amount of the event a replacement is
rewriting ("remove **that much** damage"). It exists only inside a
replacement's rewrite while the proposed event is in scope; evaluation
outside that scope fails loudly instead of reading a stale amount.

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

Two predicates read resolution-time context rather than persistent state:

- `Predicate::ProposedEvent { kind, victim }` matches the event a
  replacement is about to rewrite: the proposed kind plus, optionally, a
  card query over the victim objects' top cards. It is replacement-only —
  validation rejects it in triggered-ability conditions, duration
  conditions, and guards, where no proposed event exists and a false
  match would silently disable the clause.
- `Predicate::ProposedEventChallenge { role, other }` reads the proposed
  event's challenge context: the evaluating source must hold `role` in the
  challenge that proposed the damage, and the opposite role's object must
  match the `other` card query (play zone, owner scope resolved against
  the replacement's controller, full card match). It gates a rewrite on
  the challenge's *target* — "whenever this character challenges a damaged
  character" composes it with `ProposedEvent { kind: DamageDealt, victim }`
  scoped to the challenged side. It is replacement-only like
  `ProposedEvent`, holds nothing without a source object, and never holds
  for effect-initiated damage proposals: only the challenge-damage step
  attaches a challenge context, so effect damage dealt during a challenge
  is not challenge damage.
- `Predicate::InChallenge(ChallengeRole)` holds while the recorded
  in-progress challenge names the evaluating source object in that role
  (`Defender` for "while being challenged", `Challenger` for "while
  challenging"). Without an active challenge, or when the source is not
  the recorded participant, it is false; this is what lets a static
  ability's condition follow the challenge window.
- `Predicate::InChallengeWith { role, other }` pins the evaluated object —
  the modifier carrier or static candidate, not the expression source —
  into `role` of the challenge currently in progress and requires the
  opposite participant to match `other`'s card query (play zone; kind,
  name, state, and characteristic filters; owner resolved against the
  evaluation controller). This is the "while challenging a location"
  shape (CR 4.6.8, locations are ordinary defenders): an effect-created
  modifier outlives its source effect, so a challenge condition on its
  carrier must read the carrier (CR 6.1.13). Without an in-progress
  challenge it is false; without an evaluated object it fails loudly.
  The consumer shape for "get +N while challenging X this turn" is an
  `ApplyModifier` whose continuous amount is a `ValueExpr::Conditional`
  over this predicate with a `Duration::ThisTurn` lifetime: the duration
  owns how long the effect lasts, the amount condition owns when within
  that lifetime it applies — a `Duration::While` cannot express it, since
  a While modifier is pruned at the first checkpoint where its condition
  is false.

A state predicate of its own, `Predicate::SourceAtLocation(filter)`, reads
the evaluating source's character-to-location relation: "while here" on a
location is `Source` (the source must be a location), and a character's
"while at a location" is `Any`. A filter whose relation it cannot
establish — no source object, a non-location source, or a binding that is
not a location — fails loudly instead of matching nothing.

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
SelectPlayers
ApplyModifier
GrantAbility
CreateTrigger
CreateReplacement
MoveCards
MoveToLocation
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

### Player-ranking selections

`SelectPlayers` resolves a `SelectionExpr::Player` through the
pending-choice flow: the candidates offered are the players tied for the
maximum count of cards matching the criterion's counted query. The
criterion's query must scope its owner to `PlayerRef::Any` — the matches
group by each card's owner, so `zone: Hand, owner: Any` counts every
player's hand (card-level validation rejects any other scope with
`invalid-player-selection`, and a player selection without a criterion
has no candidate set at all). Winners are emitted in turn order, the
repo's documented total order, so tied rankings are deterministic. With
`quantity: AllMatching` every ranked winner acts; the winner set binds
as a `Binding::Players` group, which `ForEachPlayer`'s
`BoundPlayers` scope iterates — the shape Friar Tuck - Priest of
Nottingham needs ("The player or players with the most cards in their
hand chooses and discards a card").

### Sequencing

Effects resolve in written order, doing as much as possible. Official rule [CR 6.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-2) treats sentences and clauses as ordered effects.

Sequential effects with costs require `PayThen`, not merely `Sequence`. If the cost cannot be paid, the dependent effect does not happen, while other independent clauses still resolve.

### Moving to a location

`MoveToLocation` moves characters to an in-play location through the normal
move flow ([CR 4.7](https://lorcana.gg/rules/comprehensive-rules/#r-4-7)):

```text
MoveToLocation {
    characters: ObjectRef,
    destination: ObjectRef,
    free_move: bool,
    bind: Option<Binding>,
}
```

- The destination must be a named reference resolving to exactly one in-play
  location — `Source` for a location's own "move here" wording, or a binding
  established by an earlier `Select` clause for a chosen destination. An
  inline selection cannot serve, because the move cost and the arrival
  announcement depend on the destination before any character moves.
- Without `free_move`, each character's move pays the destination's move cost
  plus payment modifiers through the payment planner
  ([CR 4.7.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-7-3)). An
  unpayable move cost is a recorded outcome: that character stays where it is
  while the rest still move ([CR 6.1.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5-1)).
- With `free_move`, no cost is charged. Moving to the character's current
  location is a free no-op either way
  ([CR 4.7.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-7-2)).
- Every arrival records a `CharacterMovedToLocation` event, so arrival
  triggers resolve whether or not the move was free
  ([CR 4.7.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-7-4)).
- Validation rejects a statically known non-character mover
  (`character-only-operation`) and a statically known non-location
  destination (`location-only-operation`); the runtime fails loudly when a
  binding resolves to either.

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
(`can't challenge your characters`). Because locations have willpower and
can be challenged ([CR 4.6.8](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-8)),
the protected target may be a character or a location — including a location
source protecting its fellow locations (`your other locations can't be
challenged`) — while challengers are always characters. The restriction is
not precomputed as
a property of either side, so a low-cost challenger may still choose an
unprotected legal target and a higher-cost challenger may choose the
protected one.

`StaticModifier::PreventPlay` prevents **playing** cards — the one action
`Prevent` cannot name, because the prevented card is not an in-play object
yet. It scopes players instead of objects: `players` (the source
controller's `You`, their `Opponent`, or `Any`) names who cannot play, and
`kind` names the denied card kind. "While this character is exerted and you
have no cards in your hand, opponents can't play actions" is one static
whose `condition` carries the while-clauses. Both play paths check the
prevention at declaration, superseding permission (CR 1.2.2): the hand play
is rejected and an effect-initiated play fails as a play-restriction
violation, each without paying anything.

`StaticModifier::EntersPlayExerted` marks the character to enter play
exerted. It is an entry state the play paths apply when the marked card
enters play (CR 4.3.3) — the same enter-play state as Bodyguard's optional
exerted entry, after Shift inheritance and before the play becomes
observable — not a continuous modifier: while the card is in play the
marker reads as nothing, and the entry records no exert event. Drying and
the ready step keep their ordinary behavior, so the character readies on
its controller's next ready step. Validation accepts only the canonical
shape — an unconditional, while-source-in-play static on a character —
because the play paths honor exactly that form.

`Predicate::SourceState` encodes wordings such as "while this character is
exerted". The source identity comes from the evaluation scope, never from
a name match, so duplicate copies of one card each read their own state.

`StaticModifier::AdditionalInk` increases only the normal ink turn-action allowance. The base allowance is one; duplicate active sources add independently. Uses are counted from command-caused `InkedCard` events in the current turn, so direct effect movement into the inkwell neither consumes nor refreshes the allowance, and replaying the source does not reset uses already taken.

`StaticModifier::SingingCost` modifies the cost a character counts as while singing (CR 5.4.4.2): the effective singing cost is the printed ink cost or Singer value — the higher of the two — plus the sum of all active `SingingCost` modifications targeting the character, floored at zero. It is read at the singing-legality seam, so an increase can also shrink the singing candidates.

`StaticModifier::HandInkable` grants the inkable property to every card in the scoped players' hands for as long as the static applies (CR 4.2.2). It feeds the ink turn-action's inkable check only; it does not change the printed card, and per-player sources apply once each.

The same wording is expressible through the generic static-characteristic path: `StaticModifier::Characteristic` carrying `ModifierCharacteristic::Inkable` over a hand-zone query (`YourHand`) grants the inkable property to every hand card the query matches, read by the same ink-action seam. The characteristic is hand-scoped by validation — a non-hand target, a source target, or an owner that cannot resolve on a continuous static fails validation — and an effect-created `ApplyModifier` with `Inkable` is rejected outright, because hand cards are not in-play objects a runtime modifier could attach to. The scope ends with the source: the check re-evaluates the in-play statics at every ink action, so a mismatched-ink hand card stops being inkable the moment the granting card leaves play or its condition expires.

`StaticModifier::GrantPermission` continuously grants a `Permission` to the target for as long as the static applies — the continuous counterpart of the effect-side permission grant. The Piglet shape (granting the challenge-ready-character permission while a condition holds) and any other standing permission live here; the challenge-legality seam treats a statically granted permission exactly like an effect-granted one.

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

`StaticModifier::GrantKeywords` grants several keywords from one printed
ability — "gains Resist +1 and Ward" is one ability, not two — with each
listed keyword applying exactly like a separate single-keyword grant. The
list must be non-empty; splitting one printed static into several
same-named abilities would trip the duplicate-name check.

`StaticModifier::GrantAbility` is the continuous counterpart of the
`GrantAbility` effect: while its source is in play and its condition
holds, matching bearers may activate the named **activated** ability,
resolved from the granting card's definition at activation time. The
bearer set re-evaluates from current state at every query — no instances
are created — so the grant tracks the board exactly like a keyword grant:
a character that stops matching the target loses the ability the moment
the static stops applying, and the grant ends with its source. The
referenced ability is a **grant payload**: an activated ability with an
explicit `id` and an empty printed `name`, marking it as something the
card defines only so grants can carry it. A grant payload is never
directly activatable: activating it on an object is legal exactly when an
active static grant covers that object, so a card cannot exercise its own
payload unless its own grant targets it.

The modifier target is typed rather than name-shaped:
`StaticTarget::Source` encodes “this character” as the source object
itself, so two copies of the same card in play never buff each other
through it; `StaticTarget::Query` is a zone query re-evaluated
continuously, and combined with `exclude: Source` it encodes “your other
characters”; `StaticTarget::AnyOf(Vec<CardQuery>)` matches when at least
one sub-query matches, encoding disjunctions such as “Prince, Princess,
King, or Queen characters” in one named static instead of several
same-named ones (which would trip the duplicate-name check). Each
sub-query stays AND-composed internally — ink, name, and other filters
never OR across the list — and an empty any-of is a validation error
because it could never match. Printed statics evaluate at query time:
each copy applies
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
classifications, a printed-name match, a printed-cost comparison, a
characteristic comparison against the played card's printed definition
(`PlayedCardFilter.stat`, a `StatFilter`: "whenever you play a character
with 4 {S} or more"), or the
named play option the play used (`PlayedCardFilter.play`, a
`PlayOptionFilter` family: normal, Shift, Sing, free). The filter can also
require the played card's relation to the watching object
(`PlayedCardFilter.source`): `OtherThanSource` encodes "whenever you play
**another** item" — the played event's source is the in-play object the
play created, so the watcher's own play never matches. A trigger without a
source object (a floating generated trigger with no bound source) can never
establish that relation, so `Source` and `OtherThanSource` match nothing
rather than everything. The play option is
recorded on the `PlayedCard` event as provenance (CR 4.3.2.2), so "if you
used Shift to play them" is an event filter, not a payment query —
`WasPaymentUsed(AlternateCost)` cannot distinguish Shift from Sing. Cost
always means the definition's printed cost, never the amount paid after a
payment modifier or free play ([CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4),
[CR 4.3.5-4.3.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-5)).
The stat filter reads the definition like the other provenance filters
(instances keep their characteristics after leaving play) and evaluates
its threshold at trigger time, where no effect bindings exist — a binding
read in the threshold fails validation.
`ObjectRef::TriggeringCard` lets the resolving effect use the played card
identified by the event rather than the watching card.

The same provenance backs a source-scoped condition:
`Predicate::PlayedVia(PlayOptionFilter)` holds when the evaluating source
object's own played-card event used an option of the filter family, and
is false when the source has no recorded play. A card is played once per
object lifetime, so the predicate reads the same answer at queue time and
at resolution time; this encodes "if you used Shift to play **this**
character" on a `ThisCardPlayed` trigger, where the triggering card and
the source are the same object.

Readying is a trigger too: `TriggerExpr::ObjectReadied { card, player }`
matches an `ObjectReadied` event, which the Ready step records only for
objects that actually transition from exerted to ready (CR 3.2.1.1) and
which the `Ready` effect records under the same rule. The `player` scope
compares the event's controller — the active player in the Ready step,
the effect controller for an effect ready — relative to the watching
controller, and the `card` filter accepts only `Source`/`ThisCard`; any
other reference is a validation error because it could never match. The
trigger queues at the Ready step's game-state check and resolves at the
Set-step bag drain (CR 3.2.1.4, CR 3.2.2.3).

Damage events are watchable: `TriggerExpr::CharacterDamaged { card,
victim }` matches a `DamageDealt` event — challenge damage (CR 4.6.6) and
effect damage both record it, and a deal fully reduced by Resist is still
a deal (CR 8.8.2). The `victim` scope resolves against the damaged card's
owner, not the event's controller, which names the damage source's
controller; `None` matches any victim. `TriggerExpr::DamageRemoved {
card, player }` matches a `DamageRemoved` event, whose controller is the
removing effect's controller, so `PlayerRef::You` encodes "whenever you
remove … damage".

The two take different card filters. `CharacterDamaged` keeps the
`Source`/`ThisCard`-only discipline of ready triggers: another reference
could never match and is rejected at validation. `DamageRemoved` heals a
card that is still in play, so it carries a full `CardQuery` — Grand
Pabbie's "whenever you remove 1 or more damage from one of your
characters" is `card: { zone: Play, owner: You, card_type: Character }`.
The query's `owner` scope resolves against the healed card's owner and the
remaining filters read the healed card's live state; validation requires
the query to target the Play zone and scopes `player` like other trigger
players. Removal against a character with no damage records no event and
queues no trigger.

Departure and zone-move events are watchable as well.
`TriggerExpr::CardLeftPlay { card, player }` matches a `CardLeftPlay`
event with the same scoping discipline as the damage triggers — the
`card` filter accepts only `Source`/`ThisCard` — and the engine runs the
leaves-play provenance scan for departures exactly like banishments, so a
card's own "when he leaves play" ability queues even though the card is
no longer in play when the scan runs. Departure provenance names the
departed object for both whole-object moves and single-card effect moves,
so the scan can find the leaving card's abilities.

`TriggerExpr::CardMoved { from, to, filter }` watches zone changes by
their origin and destination zones over both recorded zone-change kinds
(`CardMoved`, and play-origin `CardLeftPlay` — a play-to-hand return is a
departure in the event vocabulary). `None` means any zone; the
`MovedCardFilter` narrows by the moved card's relation to the trigger's
source (`Source`/`OtherThanSource` against the event source), its owner
(read against the trigger controller), and its definition kind, so
"whenever one of your other characters is returned to your hand from
play" is `from: Play, to: Hand`, other-than-source, owner `You`, kind
`Character`. Trigger scopes never see resolution bindings or per-player
iteration, so `OwnerOf` and `Iterated` player references are validation
errors in every trigger scope.

Putting a card into the inkwell is its own watchable event:
`TriggerExpr::CardInked { inkwell, card }` matches an `InkedCard` event,
one per inked card, so inking a batch of cards is one trigger opportunity
per card (CR 4.2). The turn ink action, effect-initiated inks, and zone
moves into the inkwell all record this event. The `inkwell` scope reads
the destination inkwell's owner — the player whose inkwell accepted the
card — encoding "whenever a card is put into your inkwell"; the `card`
scope reads the inked card's owner, encoding "whenever one of your cards
is inked". Both scopes resolve against the trigger controller; `None`
matches any inkwell or any card.

Moves between locations are watchable too:
`TriggerExpr::CharacterMovedToLocation { location, player }` matches a
`CharacterMovedToLocation` event (CR 4.7.4), which the move turn action
records once per successful move with the destination object as
provenance. `location: Source` encodes a location's "whenever a character
moves here" and `None` matches any destination; any other location
reference fails loudly. The `player` scope resolves against the player who
made the move.

"While here" location abilities ([CR 5.6.6](https://lorcana.gg/rules/comprehensive-rules/#r-5-6-6))
use `TriggerExpr::EventAtLocation { subject, trigger }`. The `subject`
reads the event's character from the event's own provenance:
`HereSubject::EventSource` is the event's source object (the questing
character, the challenging character, or the banished character), and
`HereSubject::Banisher` is the challenge provenance's banisher. The
subject must be at the watching location when the event happens, and the
inner trigger then matches with the subject as its watcher, so the inner
trigger's filters read the event's character rather than the location.
A banished subject's object dissolves before triggers scan, so the
banishment seams snapshot the subject's location onto the event
(`subject_at_location`) alongside the keyword snapshot. Validation
restricts the wrapper to location-kind definitions, and the inner trigger
to the event kinds a "while here" wording can be about — quest, challenge
declaration, challenge banishment, or any banishment — with each subject
paired only with the participations it can match.

Discards are watchable too: `TriggerExpr::CardDiscarded { filter, player
}` matches a `CardDiscarded` event, one per discarded card, so a batch
discard of N cards is N trigger opportunities. The `player` scope resolves
against the discarded card's **owner** — the player whose hand the card
left — because the event's controller names the discarding effect (the
same separation as the damage victim's scope). The optional
`DiscardedCardFilter` reads only printed data (definition kind,
classifications, name): a discarded card keeps its instance but has no
object, so there is no live state and no keyword snapshot to read.
Discards that a payment plan applies as a **cost** record no
`CardDiscarded` event today (only `PaymentApplied`), so a discard trigger
observes effect discards, not cost discards.

Paying a card's play cost is observable too:
`TriggerExpr::PaymentApplied { player, kind, amount }` matches a
`PaymentApplied` event, encoding "whenever you pay N {I} or less to play
a card" (CR 4.3.2). The trigger is fixed to play-purpose payments —
`PlayCard` and `PlayAction` — so normal plays of characters, items, and
actions all match, while alternate costs (Shift, singing, free plays)
record `AlternateCost` and never match. The `player` scope reads the
payer, the event's controller. The `kind` scope requires the payment to
have consumed at least one resource of that kind, and the `amount` bound
(`PaymentAmountBound::Exactly` or `AtMost`) is measured against the total
ink paid — exerted ink cards plus removed ink drop counters (CR 4.3.2.4)
— read from the completed payment record, so a mixed payment cannot
exceed the bound by hiding ink in the other resource. Because CR 1.13.1.2
keeps ink cards and ink drop counters distinct, a payment made only of
ink drop counters does not match `kind: Ink`. The played card is not the
event's affected card — those are the payment resources — but the
provenance chain from the event's `payment.id` to the payment record's
`source_instance` identifies it.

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

### Player-scoped turn boundaries

`TriggerExpr::StartOfTurn` and `TriggerExpr::EndOfTurn` are unscoped: each
instance watches every player's boundary. Printed text scopes them to a
player relative to the trigger's controller, and the canonical composition
does that scoping with `Predicate::ControllerIsActive` on the trigger's
condition, never with new trigger vocabulary:

- **Your turn** ("At the start/end of your turn"): the bare boundary
  trigger plus `condition: ControllerIsActive` — the condition holds only
  when the boundary belongs to the controller. The encoded Beast – Tragic
  Hero pattern is exactly this (`cards/beast-tragic-hero.ron`).
- **Each opponent's turn** ("At the start/end of each opponent's turn"):
  the bare boundary trigger plus `Not(ControllerIsActive)` — the Dopey –
  Always Playful pattern pinned by the engine tests
  (`crates/lorcana-core/tests/turn_actions/durations.rs`); the predicate's
  own docs define the negation as an opponent's turn.
- **Any turn** ("At the start/end of a turn" with no scoping qualifier):
  the bare boundary trigger with no condition.
- **During an opponent's turn, whenever X** ("during your turn" likewise):
  the wording's trigger is the inner event X, not a boundary. The window
  qualifier becomes `Not(ControllerIsActive)` on the inner trigger's
  condition; "during your turn" becomes `ControllerIsActive`.

The boundary events carry their controller as provenance, and the scan
happens at the checkpoint immediately after the boundary event is recorded,
while the boundary player is still active — so the guard composition and a
provenance read coincide in the real flow, and the composition remains
testable through the ordinary condition machinery (see
`crates/lorcana-core/tests/turn_actions/turn_boundary.rs`).

`Predicate::ControllerIsActive` compares the active player with the
resolving ability's controller; negating it covers opponent-turn conditions.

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
  classifications, printed-cost bound, bound printed-cost ceiling, source
  zone) checked at the play
  seam before any candidate moves; `at_most_cost_of` caps a candidate's
  printed cost at a bound card's printed cost, encoding "the same cost or
  less" wordings whose ceiling is known only at resolution; see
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
  outcome through a value comparison. Inside per-player iteration the
  optional clause is offered to the **iterated** player — "each player may
  draw a card" gives every player their own decision, and one player's
  decline never decides for another.
- Reference-derived name matching covers `AnyNameOf` (a bound card's
  any-name set), evaluated against the any-name sets of loaded definitions.
- `ValueExpr::DamageOn { of }` reads the damage currently on referenced
  in-play objects (source identities or card bindings), summed; every
  referenced card must be in play or evaluation fails loudly. It is a
  value, not a `Characteristic` — damage is never modified through the
  modifier algebra — and works in effect amounts ("draw cards equal to the
  damage on chosen character") and static amounts ("+1 {L} for each 1
  damage on him", recalculated continuously).
- `EventQuery::CountKindPlayedThisTurn { kind }` counts the controller's
  plays of one card kind this turn, one count per play event, reading the
  played definition from event provenance. Combined with a
  `ValueComparison >= n` condition at trigger time it gates wordings such
  as "whenever you play a second action in a turn": a character play
  never advances an action count.
- `PlayerRef::OwnerOf(binding)` names the owner of the single card a
  binding holds, for effect player scopes ("its player draws a card").
  The binding must hold exactly one card — anything else would guess a
  player and fails loudly instead. Trigger scopes reject it (they resolve
  before bindings exist); card queries reject it because a zone query
  spans zones.
- `EffectExpr::GrantPermission { target, grant, duration }` permits a
  normally-illegal action while active — the counterpart of prevention,
  and like it a typed primitive rather than a flag on an amount.
  `PermissionGrant::ChallengeReadyCharacters` waives the
  exerted-defender requirement (CR 4.6.4.2) for the bearer's challenges,
  including the Bodyguard limiter's view of what is challengeable.
  Prevention stays supreme (CR 1.2.2): grants live in their own registry
  and never flow through the prevention checks.
- `EffectExpr::DrawCardOwners { of, count }` draws for the owners of
  referenced cards, in ascending card order, for wordings that bind
  several cards and send each one's player a draw.
- `EffectExpr::PlayCards` names its source zone through
  `EffectPlayRestrictions.source_zone` (default: the hand) and carries an
  `enter_exerted` flag for printed "they enter play exerted" wordings; a
  deck-top play validates the candidate against the declared zone before
  paying, records the same play provenance as a hand play, and an action
  played this way still resolves as nested work and moves to the discard.
- `EffectExpr::CreateTrigger` carries `carry_bindings`: named bindings
  snapshotted at creation, stored on the generated effect, copied into
  the queued trigger's context, and seeded into the resolving context at
  resolution — so a delayed "at the end of the turn, banish them" acts on
  the cards bound earlier in the turn even though the creating resolution
  finished long before. Every carried name must be established by an
  earlier clause (validation enforces it), and queue-time guards evaluate
  without the snapshot (only the carried effect resolves with it).
